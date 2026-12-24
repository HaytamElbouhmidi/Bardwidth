//! Bardwidth v0.22.0 | Buffered native audio and source details through the managed runtime.

use crate::{
    playback_retry::{Failure, FailureKind},
    youtube_runtime,
};
use rodio::{Decoder, Source};
use std::{
    io::{self, Cursor, Read},
    process::{Child, Command, Stdio},
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
        mpsc::{self, RecvTimeoutError},
    },
    thread,
    time::{Duration, Instant},
};

/// What a video states about itself. The same request that prepares the audio returns it.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Details {
    pub language: Option<String>,
    pub category: Option<String>,
    pub tags: Vec<String>,
    pub channel_id: Option<String>,
    pub album: Option<String>,
    pub about: String,
}

#[derive(Clone)]
pub struct Clip {
    data: Arc<[u8]>,
    pub analysis: crate::audio_analysis::Analysis,
    pub details: Box<Details>,
}

impl Clip {
    pub(crate) fn from_bytes(data: Vec<u8>) -> Result<Self, String> {
        let clip = Self {
            data: data.into(),
            analysis: crate::audio_analysis::Analysis::default(),
            details: Box::default(),
        };
        let mut decoder = clip.decoder()?;
        // A valid container can still have no usable packets after a truncated download.
        let first_frame = usize::from(decoder.channels());
        if first_frame == 0 {
            return Err("YouTube returned audio with no playable channels.".into());
        }
        for _ in 0..first_frame {
            if !decoder.next().is_some_and(f32::is_finite) {
                return Err(
                    "YouTube returned audio with no decodable samples. Try another track.".into(),
                );
            }
        }
        Ok(clip)
    }

    /// The memory that its sound takes. Copies of a clip share it.
    pub fn size(&self) -> usize {
        self.data.len()
    }

    pub fn decoder(&self) -> Result<Decoder<Cursor<Arc<[u8]>>>, String> {
        Decoder::builder()
            .with_data(Cursor::new(self.data.clone()))
            .with_byte_len(self.data.len() as u64)
            .with_seekable(true)
            .build()
            .map_err(|error| format!("Bardwidth could not decode the YouTube audio. {error}"))
    }
}

const MAX_AUDIO_BYTES: usize = 24 * 1024 * 1024;
const AUDIO_FORMAT: &str = "140[ext=m4a][acodec=mp4a.40.2][audio_channels<=?2][protocol=https]/bestaudio[ext=m4a][acodec=mp4a.40.2][audio_channels<=?2][protocol=https]";
const AUDIO_FILTER: &str = "live_status=not_live & filesize <=? 25165824";
const AUDIO_TOO_LARGE: &str =
    "This YouTube track exceeds the 24 MiB audio limit. Choose a shorter track.";
const ACCESS_DENIED: &str =
    "YouTube refused access to this audio. Try another track or try again later.";
const RATE_LIMITED: &str =
    "YouTube is limiting audio requests. Wait a few minutes before trying again.";
const SCRIPT_FAILED: &str =
    "YouTube's playback challenge could not be completed. Check for a Bardwidth update.";
const NETWORK_FAILED: &str =
    "The YouTube audio download was interrupted. Check the connection and try again.";
const PRIVATE_VIDEO: &str = "This video is unavailable without signing in. Choose another track.";
const LIVE_VIDEO: &str =
    "Live streams and premieres cannot be buffered for playback. Choose a finished track.";
const FILTERED_VIDEO: &str =
    "This video is live or its audio exceeds the 24 MiB limit. Choose a finished, shorter track.";
const MAX_DIAGNOSTIC_LINE: usize = 2 * 1024;
const MAX_DETAIL_LINE: usize = 16 * 1024;
const DETAIL_MARK: &[u8] = b"BARDWIDTH-";
/// Printed as JSON on one line each, so no title or description can add a line of its own.
const DETAIL_FIELDS: [&str; 3] = [
    "before_dl:BARDWIDTH-SONG %(.{language,categories,channel_id,album})j",
    "before_dl:BARDWIDTH-TAGS %(tags.:24)j",
    "before_dl:BARDWIDTH-ABOUT %(description.:600)j",
];
const STARTUP_BUDGET: Duration = Duration::from_secs(30);
const POLL: Duration = Duration::from_millis(25);
const CANCELLED: &str = "YouTube loading was canceled.";
const UNAVAILABLE: &str =
    "This video has no available compatible audio. Try another video or update Bardwidth.";

pub fn load(id: &str, cancel: &AtomicBool) -> Result<Clip, Failure> {
    let url = video_url(id).ok_or("This YouTube video ID is invalid.")?;
    if cancel.load(Ordering::Relaxed) {
        return Err(classify_failure(CANCELLED));
    }
    #[cfg(test)]
    if let Some(folder) = std::env::var_os("BARDWIDTH_SONGS_INSTEAD_OF_YOUTUBE") {
        return tests::from_folder(folder.as_ref(), id, cancel);
    }
    let runtime = youtube_runtime::prepare(cancel).map_err(|message| {
        if cancel.load(Ordering::Relaxed) {
            classify_failure(CANCELLED)
        } else {
            crate::playback_retry::transport_failure(&message)
        }
    })?;
    if cancel.load(Ordering::Relaxed) {
        return Err(classify_failure(CANCELLED));
    }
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
            "--no-playlist",
            "--no-progress",
            "--use-extractors",
            "youtube",
            "--socket-timeout",
            "6",
            "--retries",
            "1",
            "--extractor-retries",
            "0",
            "--match-filters",
            AUDIO_FILTER,
            "--downloader",
            "native",
            "--fixup",
            "never",
            "--max-filesize",
            "24M",
            "--format",
            AUDIO_FORMAT,
            "--output",
            "-",
            // Printing fields normally hides the size and filter messages read below.
            "--no-simulate",
            "--no-quiet",
        ])
        .args(DETAIL_FIELDS.iter().flat_map(|field| ["--print", field]))
        .arg("--")
        .arg(url)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());

    let (data, details) = download(command, cancel).map_err(classify_failure)?;
    finish(data, details, cancel)
}

/// Turn a complete download into a song that can start at once.
fn finish(data: Vec<u8>, details: Details, cancel: &AtomicBool) -> Result<Clip, Failure> {
    if cancel.load(Ordering::Relaxed) {
        return Err(classify_failure(CANCELLED));
    }
    // Check the complete container before the adapted AAC remuxer restores its tables.
    let data = crate::ytm_mp4::prepare(data)?;
    let mut clip = Clip::from_bytes(data).map_err(Failure::from)?;
    clip.details = Box::new(details);
    clip.analysis = crate::audio_analysis::analyze(clip.decoder()?, cancel);
    if cancel.load(Ordering::Relaxed) {
        return Err(classify_failure(CANCELLED));
    }
    Ok(clip)
}

fn classify_failure(message: &str) -> Failure {
    let kind = match message {
        CANCELLED => FailureKind::Cancelled,
        RATE_LIMITED => FailureKind::RateLimited,
        NETWORK_FAILED | ACCESS_DENIED => FailureKind::Temporary,
        "YouTube audio took too long to load. Try again or choose another track." => {
            FailureKind::Temporary
        }
        _ => FailureKind::Permanent,
    };
    Failure::new(kind, message)
}

fn video_url(id: &str) -> Option<String> {
    (id.len() == 11
        && id
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'_' | b'-')))
    .then(|| format!("https://www.youtube.com/watch?v={id}"))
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

fn download(mut command: Command, cancel: &AtomicBool) -> Result<(Vec<u8>, Details), &'static str> {
    if cancel.load(Ordering::Relaxed) {
        return Err(CANCELLED);
    }
    let deadline = Instant::now() + STARTUP_BUDGET;
    let mut running = Running(
        command
            .spawn()
            .map_err(|_| "Bardwidth could not start yt-dlp.")?,
    );
    let output = running.0.stdout.take().ok_or(UNAVAILABLE)?;
    let diagnostic = running.0.stderr.take().ok_or(UNAVAILABLE)?;
    let (tx, rx) = mpsc::channel();
    thread::Builder::new()
        .name("bardwidth-youtube-output".into())
        .spawn(move || {
            let _ = tx.send(read_bounded(output, MAX_AUDIO_BYTES));
        })
        .map_err(|_| "Bardwidth could not open the yt-dlp output.")?;

    let (diagnostic_tx, diagnostic_rx) = mpsc::sync_channel(1);
    thread::Builder::new()
        .name("bardwidth-youtube-diagnostic".into())
        .spawn(move || {
            let _ = diagnostic_tx.send(read_status(diagnostic));
        })
        .map_err(|_| "Bardwidth could not read the YouTube helper status.")?;

    let mut data = None;
    let mut diagnostic = None;
    loop {
        if cancel.load(Ordering::Relaxed) {
            return Err(CANCELLED);
        }
        if Instant::now() >= deadline {
            return Err("YouTube audio took too long to load. Try again or choose another track.");
        }
        if data.is_none() {
            match rx.recv_timeout(POLL) {
                Ok(result) => data = Some(result?),
                Err(RecvTimeoutError::Timeout) => {}
                Err(RecvTimeoutError::Disconnected) => return Err(UNAVAILABLE),
            }
        } else {
            thread::sleep(POLL);
        }
        if diagnostic.is_none() {
            match diagnostic_rx.try_recv() {
                Ok(result) => diagnostic = Some(result),
                Err(mpsc::TryRecvError::Empty) => {}
                Err(mpsc::TryRecvError::Disconnected) => {
                    diagnostic = Some((Diagnostic::Unknown, Details::default()));
                }
            }
        }
        if let Some(status) = running.0.try_wait().map_err(|_| UNAVAILABLE)? {
            // Wait for both pipes so a size rejection with exit status zero stays visible.
            if data.is_some() && diagnostic.is_some() {
                let (reason, details) = diagnostic.take().unwrap();
                return match data
                    .take()
                    .filter(|bytes| status.success() && !bytes.is_empty())
                {
                    Some(bytes) => Ok((bytes, details)),
                    None => Err(reason.message()),
                };
            }
        }
    }
}

fn read_bounded(mut source: impl Read, limit: usize) -> Result<Vec<u8>, &'static str> {
    let mut buffer = [0_u8; 16 * 1024];
    let mut bytes = Vec::new();
    loop {
        let allowed = buffer.len().min(limit - bytes.len() + 1);
        let read = match source.read(&mut buffer[..allowed]) {
            Ok(read) => read,
            Err(error) if error.kind() == io::ErrorKind::Interrupted => continue,
            Err(_) => return Err(UNAVAILABLE),
        };
        if read == 0 {
            return Ok(bytes);
        }
        let needed = bytes.len() + read;
        if needed > limit {
            return Err(AUDIO_TOO_LARGE);
        }
        if needed > bytes.capacity() {
            let capacity = bytes.capacity().saturating_mul(2).max(needed).min(limit);
            bytes
                .try_reserve_exact(capacity - bytes.len())
                .map_err(|_| "Bardwidth could not allocate the YouTube audio buffer.")?;
        }
        bytes.extend_from_slice(&buffer[..read]);
    }
}

#[derive(Clone, Copy, Debug, Default, Eq, Ord, PartialEq, PartialOrd)]
pub(crate) enum Diagnostic {
    #[default]
    Unknown,
    Format,
    Script,
    Network,
    Live,
    Filtered,
    Private,
    Access,
    RateLimit,
    Size,
}

impl Diagnostic {
    pub(crate) fn message(self) -> &'static str {
        match self {
            Self::Unknown | Self::Format => UNAVAILABLE,
            Self::Script => SCRIPT_FAILED,
            Self::Network => NETWORK_FAILED,
            Self::Live => LIVE_VIDEO,
            Self::Filtered => FILTERED_VIDEO,
            Self::Private => PRIVATE_VIDEO,
            Self::Access => ACCESS_DENIED,
            Self::RateLimit => RATE_LIMITED,
            Self::Size => AUDIO_TOO_LARGE,
        }
    }

    fn from_line(line: &[u8]) -> Self {
        let line = String::from_utf8_lossy(line).to_ascii_lowercase();
        if line.contains("does not pass filter")
            && line.contains("filesize")
            && line.contains("live_status")
        {
            Self::Filtered
        } else if line.contains("larger than max-filesize")
            || line.contains("exceeds the 24 mib")
            || (line.contains("does not pass filter") && line.contains("filesize"))
        {
            Self::Size
        } else if line.contains("http error 429") || line.contains("too many requests") {
            Self::RateLimit
        } else if line.contains("http error 403") || line.contains("403 forbidden") {
            Self::Access
        } else if line.contains("private video")
            || line.contains("sign in to")
            || line.contains("members-only")
            || line.contains("members only")
        {
            Self::Private
        } else if line.contains("live_status") && line.contains("does not pass filter") {
            Self::Live
        } else if [
            "timed out",
            "connection reset",
            "unable to download video data",
            "incomplete read",
            "bytes missing",
            "temporary failure in name resolution",
        ]
        .iter()
        .any(|needle| line.contains(needle))
        {
            Self::Network
        } else if [
            "challenge solving failed",
            "signature extraction failed",
            "nsig extraction failed",
            "no supported javascript runtime",
            "javascript runtime is not available",
        ]
        .iter()
        .any(|needle| line.contains(needle))
        {
            Self::Script
        } else if line.contains("requested format is not available") {
            Self::Format
        } else {
            Self::Unknown
        }
    }
}

impl Details {
    fn read_line(&mut self, line: &[u8]) {
        #[derive(Default, serde::Deserialize)]
        #[serde(default)]
        struct Song {
            language: Option<String>,
            categories: Option<Vec<String>>,
            channel_id: Option<String>,
            album: Option<String>,
        }
        let value = |mark: &str| {
            line.strip_prefix(mark.as_bytes())
                .and_then(|text| std::str::from_utf8(text).ok())
                .map(str::trim)
        };
        if let Some(song) =
            value("BARDWIDTH-SONG ").and_then(|text| serde_json::from_str::<Song>(text).ok())
        {
            self.language = song.language;
            self.category = song.categories.and_then(|names| names.into_iter().next());
            self.channel_id = song.channel_id;
            self.album = song.album;
        } else if let Some(tags) =
            value("BARDWIDTH-TAGS ").and_then(|text| serde_json::from_str::<Vec<String>>(text).ok())
        {
            self.tags = tags;
        } else if let Some(about) =
            value("BARDWIDTH-ABOUT ").and_then(|text| serde_json::from_str::<String>(text).ok())
        {
            self.about = about;
        }
    }
}

pub(crate) fn read_diagnostic(source: impl Read) -> Diagnostic {
    read_status(source).0
}

fn read_status(mut source: impl Read) -> (Diagnostic, Details) {
    let mut result = Diagnostic::Unknown;
    let mut details = Details::default();
    let mut buffer = [0_u8; 4096];
    let mut line = Vec::with_capacity(MAX_DIAGNOSTIC_LINE);
    let mut finish = |line: &[u8], details: &mut Details| {
        if line.starts_with(DETAIL_MARK) {
            details.read_line(line);
        } else {
            result = result.max(Diagnostic::from_line(line));
        }
    };
    loop {
        let read = match source.read(&mut buffer) {
            Ok(read) => read,
            Err(error) if error.kind() == io::ErrorKind::Interrupted => continue,
            Err(_) => break,
        };
        if read == 0 {
            break;
        }
        for &byte in &buffer[..read] {
            let limit = if line.starts_with(DETAIL_MARK) {
                MAX_DETAIL_LINE
            } else {
                MAX_DIAGNOSTIC_LINE
            };
            if matches!(byte, b'\n' | b'\r') {
                finish(&line, &mut details);
                line.clear();
            } else if line.len() < limit {
                line.push(byte);
            }
        }
    }
    finish(&line, &mut details);
    (result, details)
}

#[cfg(test)]
mod tests {
    use super::*;
    use rodio::Source;

    const AAC_FLAT: &[u8] = include_bytes!("../tests/audio/aac-lc-flat.m4a");
    const AAC_FRAGMENTED: &[u8] = include_bytes!("../tests/audio/aac-lc-fragmented.m4a");
    const AAC_SILENCE: &[u8] = include_bytes!("../tests/audio/aac-lc-silence.m4a");

    /// The complete player can run beside a real game without the network. The songs come from a
    /// folder, after the time that a download takes.
    pub(super) fn from_folder(
        folder: &std::path::Path,
        id: &str,
        cancel: &AtomicBool,
    ) -> Result<Clip, Failure> {
        println!("        loads {id}");
        for _ in 0..40 {
            if cancel.load(Ordering::Relaxed) {
                println!("        dropped {id}");
                return Err(classify_failure(CANCELLED));
            }
            thread::sleep(Duration::from_millis(100));
        }
        let data = std::fs::read(folder.join(format!("{id}.m4a")))
            .map_err(|_| classify_failure(UNAVAILABLE))?;
        finish(data, Details::default(), cancel)
    }

    #[test]
    fn actual_aac_lc_decodes_entire_flat_and_multifragment_tones_and_seeks() {
        for source in [AAC_FLAT, AAC_FRAGMENTED] {
            let clip = Clip::from_bytes(crate::ytm_mp4::prepare(source.to_vec()).unwrap()).unwrap();
            let mut decoder = clip.decoder().unwrap();
            let channels = usize::from(decoder.channels());
            let rate = decoder.sample_rate() as usize;
            let samples: Vec<_> = decoder.by_ref().step_by(channels).collect();
            assert!((rate * 19 / 10..rate * 21 / 10).contains(&samples.len()));
            assert!(samples.iter().all(|sample| sample.is_finite()));
            let frequency = |samples: &[f32]| {
                samples
                    .windows(2)
                    .filter(|pair| pair[0] <= 0.0 && pair[1] > 0.0)
                    .count() as f32
                    * rate as f32
                    / samples.len() as f32
            };
            assert!((425.0..455.0).contains(&frequency(&samples[rate / 4..rate * 3 / 4])));
            decoder.try_seek(Duration::from_millis(1400)).unwrap();
            let later: Vec<_> = decoder.by_ref().step_by(channels).take(rate / 3).collect();
            assert!((850.0..910.0).contains(&frequency(&later)));
            decoder.try_seek(Duration::from_millis(200)).unwrap();
            let earlier: Vec<_> = decoder.step_by(channels).take(rate / 3).collect();
            assert!((425.0..455.0).contains(&frequency(&earlier)));
        }
    }

    #[test]
    fn valid_aac_silence_is_playable_and_header_only_audio_is_rejected() {
        let clip =
            Clip::from_bytes(crate::ytm_mp4::prepare(AAC_SILENCE.to_vec()).unwrap()).unwrap();
        let samples: Vec<_> = clip.decoder().unwrap().collect();
        assert!(samples.len() > 8_000);
        assert!(
            samples
                .iter()
                .all(|sample| sample.is_finite() && sample.abs() < 0.0001)
        );
        let first_fragment = AAC_FRAGMENTED
            .windows(4)
            .position(|word| word == b"moof")
            .unwrap()
            - 4;
        assert!(Clip::from_bytes(AAC_FRAGMENTED[..first_fragment].to_vec()).is_err());
        assert!(crate::ytm_mp4::prepare(AAC_FRAGMENTED[..first_fragment].to_vec()).is_err());
        assert!(crate::ytm_mp4::prepare(AAC_FLAT[..AAC_FLAT.len() - 1].to_vec()).is_err());
    }

    #[test]
    fn unsupported_aac_packets_are_rejected_before_playback() {
        let mut bytes = AAC_FLAT.to_vec();
        let media = bytes.windows(4).position(|word| word == b"mdat").unwrap() + 4;
        // AAC coupling channel elements are unsupported by the bundled decoder.
        bytes[media..].fill(0x40);
        let bytes = crate::ytm_mp4::prepare(bytes).unwrap();
        assert!(Clip::from_bytes(bytes).is_err());
    }

    #[test]
    fn helper_diagnostics_are_bounded_static_and_specific() {
        for (line, expected) in [
            (
                "ERROR: HTTP Error 403: Forbidden https://private.invalid/path?token=secret",
                ACCESS_DENIED,
            ),
            ("ERROR: HTTP Error 429: Too Many Requests", RATE_LIMITED),
            ("WARNING: Signature extraction failed", SCRIPT_FAILED),
            ("ERROR: Private video. Sign in to view it", PRIVATE_VIDEO),
            (
                "[download] File is larger than max-filesize (60000000 bytes > 25165824 bytes). Aborting.",
                AUDIO_TOO_LARGE,
            ),
            (
                "Track does not pass filter (live_status=not_live & filesize <=? 25165824), skipping ..",
                FILTERED_VIDEO,
            ),
            ("ERROR: The read operation timed out", NETWORK_FAILED),
        ] {
            let result = read_diagnostic(line.as_bytes()).message();
            assert_eq!(result, expected);
            assert!(!result.contains("https://"));
            assert!(!result.contains("secret"));
        }
        let mut noisy = vec![b'x'; 2 * 1024 * 1024];
        noisy.extend_from_slice(
            b"\nWARNING: challenge solving failed\nERROR: Requested format is not available\n",
        );
        assert_eq!(read_diagnostic(noisy.as_slice()), Diagnostic::Script);
    }

    #[cfg(unix)]
    #[test]
    fn helper_stderr_cannot_block_audio_and_zero_status_rejections_are_reported() {
        let mut helper = Command::new("sh");
        helper.args(["-c", "i=0\nwhile [ \"$i\" -lt 4096 ]\ndo\nprintf 'Diagnostic output that must always be drained from the pipe.\\n' >&2\ni=$((i + 1))\ndone\nprintf '[download] File is larger than max-filesize\\n' >&2\n"])
            .stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::piped());
        assert_eq!(
            download(helper, &AtomicBool::new(false)).unwrap_err(),
            AUDIO_TOO_LARGE
        );
        let mut helper = Command::new("sh");
        helper
            .args([
                "-c",
                "printf 'audio'\nprintf 'WARNING: challenge solving failed\\n' >&2\n",
            ])
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());
        assert_eq!(
            download(helper, &AtomicBool::new(false)).unwrap(),
            (b"audio".to_vec(), Details::default())
        );
    }

    #[test]
    fn source_details_arrive_beside_audio_without_hiding_failures() {
        let about = "\\ud83d\\udd25".repeat(600);
        let script = format!(
            "printf 'audio'\ncat >&2 <<'END'\n[youtube] Extracting URL\n\
BARDWIDTH-SONG {{\"language\": \"hi\", \"categories\": [\"Music\"], \"channel_id\": \"UC1\"}}\n\
BARDWIDTH-TAGS [\"gurenge\", \"hindi cover\"]\nBARDWIDTH-ABOUT \"{about}\"\n\
[info] BARDWIDTH-SONG {{\"language\": \"en\"}}\nEND\n"
        );
        let run = |script: &str| {
            let mut helper = Command::new("sh");
            helper
                .args(["-c", script])
                .stdin(Stdio::null())
                .stdout(Stdio::piped())
                .stderr(Stdio::piped());
            download(helper, &AtomicBool::new(false))
        };
        let (audio, details) = run(&script).unwrap();
        assert_eq!(audio, b"audio");
        assert_eq!(details.language.as_deref(), Some("hi"));
        assert_eq!(details.category.as_deref(), Some("Music"));
        assert_eq!(details.channel_id.as_deref(), Some("UC1"));
        assert_eq!(details.tags, ["gurenge", "hindi cover"]);
        assert_eq!(details.about.chars().count(), 600);

        for missing in ["NA", "null", "{", "[1]", "\"text\""] {
            let script = format!(
                "printf 'audio'\nprintf 'BARDWIDTH-SONG {missing}\\nBARDWIDTH-TAGS {missing}\\n' >&2\n"
            );
            let (_, details) = run(&script).unwrap();
            assert_eq!(details.language, None, "{missing}");
            assert!(details.tags.is_empty(), "{missing}");
        }
        assert_eq!(
            run(
                "printf 'BARDWIDTH-SONG {}\\n[download] File is larger than max-filesize\\n' >&2\n"
            )
            .unwrap_err(),
            AUDIO_TOO_LARGE
        );
    }

    #[test]
    fn buffered_audio_seeks_both_directions_without_copying_or_loading_again() {
        let samples: Vec<i16> = (0..16_000)
            .map(|frame| if frame < 8_000 { 8_192 } else { -8_192 })
            .collect();
        let payload = samples.len() as u32 * 2;
        let mut wave = Vec::new();
        wave.extend_from_slice(b"RIFF");
        wave.extend_from_slice(&(36 + payload).to_le_bytes());
        wave.extend_from_slice(b"WAVEfmt ");
        wave.extend_from_slice(&16_u32.to_le_bytes());
        wave.extend_from_slice(&1_u16.to_le_bytes());
        wave.extend_from_slice(&1_u16.to_le_bytes());
        wave.extend_from_slice(&8_000_u32.to_le_bytes());
        wave.extend_from_slice(&16_000_u32.to_le_bytes());
        wave.extend_from_slice(&2_u16.to_le_bytes());
        wave.extend_from_slice(&16_u16.to_le_bytes());
        wave.extend_from_slice(b"data");
        wave.extend_from_slice(&payload.to_le_bytes());
        for sample in samples {
            wave.extend_from_slice(&sample.to_le_bytes());
        }
        let clip = Clip::from_bytes(wave).unwrap();
        let saved = clip.clone();
        assert!(Arc::ptr_eq(&clip.data, &saved.data));
        let mut decoder = clip.decoder().unwrap();
        assert_eq!(decoder.total_duration(), Some(Duration::from_secs(2)));
        assert!(decoder.next().unwrap() > 0.);
        decoder.try_seek(Duration::from_millis(1500)).unwrap();
        assert!(decoder.next().unwrap() < 0.);
        decoder.try_seek(Duration::from_millis(250)).unwrap();
        assert!(decoder.next().unwrap() > 0.);
        assert!(saved.decoder().unwrap().next().unwrap() > 0.);
    }

    #[test]
    fn only_builds_canonical_single_video_urls() {
        assert_eq!(
            video_url("Ab_cd-Ef123").as_deref(),
            Some("https://www.youtube.com/watch?v=Ab_cd-Ef123")
        );
        for invalid in [
            "Ab_cd-Ef12",
            "Ab_cd/Ef123",
            "Ab_cd&Ef123",
            "Ab_cd\nEf123",
            "https://youtu.be/Ab_cd-Ef123",
        ] {
            assert!(video_url(invalid).is_none());
        }
    }

    #[test]
    fn audio_reads_stop_at_the_limit() {
        assert_eq!(read_bounded(Cursor::new([1, 2, 3]), 3), Ok(vec![1, 2, 3]));
        assert!(read_bounded(Cursor::new([1, 2, 3, 4]), 3).is_err());
    }

    #[test]
    fn cancellation_does_not_start_a_helper() {
        let result = load("Ab_cd-Ef123", &AtomicBool::new(true));
        let error = result.err().unwrap();
        assert_eq!(error.kind, FailureKind::Cancelled);
        assert_eq!(error.message, CANCELLED);
    }
}
