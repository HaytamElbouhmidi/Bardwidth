//! Bardwidth v0.3.0 | Native audio from the user's installed yt-dlp helper.

use rodio::Decoder;
use std::{
    env,
    io::{Cursor, Read},
    path::PathBuf,
    process::{Child, Command, Stdio},
    sync::{
        atomic::{AtomicBool, Ordering},
        mpsc::{self, RecvTimeoutError},
    },
    thread,
    time::{Duration, Instant},
};

pub type Clip = Decoder<Cursor<Vec<u8>>>;

const MAX_AUDIO_BYTES: usize = 24 * 1024 * 1024;
const STARTUP_BUDGET: Duration = Duration::from_secs(30);
const POLL: Duration = Duration::from_millis(25);
const CANCELLED: &str = "YouTube loading was canceled.";
const UNAVAILABLE: &str =
    "This video has no available compatible audio. Try another video or check for a yt-dlp update.";

#[cfg(windows)]
const HELPER: &str = "yt-dlp.exe";
#[cfg(not(windows))]
const HELPER: &str = "yt-dlp";

pub fn load(id: &str, cancel: &AtomicBool) -> Result<Clip, String> {
    let url = video_url(id).ok_or("This YouTube video ID is invalid.")?;
    if cancel.load(Ordering::Relaxed) {
        return Err(CANCELLED.into());
    }
    let helper = helper_path().ok_or_else(|| {
        format!("Install yt-dlp and place {HELPER} beside Bardwidth or add it to PATH to play YouTube audio.")
    })?;
    let mut command = Command::new(helper);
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
            "live_status=not_live",
            "--downloader",
            "native",
            "--fixup",
            "never",
            "--max-filesize",
            "24M",
            "--format",
            "bestaudio[ext=m4a][acodec^=mp4a][protocol=https]",
            "--output",
            "-",
            "--",
        ])
        .arg(url)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null());

    let data = download(command, cancel)?;
    if cancel.load(Ordering::Relaxed) {
        return Err(CANCELLED.into());
    }
    let len = data.len() as u64;
    Clip::builder()
        .with_data(Cursor::new(data))
        .with_hint("m4a")
        .with_byte_len(len)
        .build()
        .map_err(|_| "Bardwidth could not decode the YouTube audio.".into())
}

fn video_url(id: &str) -> Option<String> {
    (id.len() == 11
        && id
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'_' | b'-')))
    .then(|| format!("https://www.youtube.com/watch?v={id}"))
}

fn helper_path() -> Option<PathBuf> {
    let sibling = env::current_exe()
        .ok()
        .and_then(|app| app.parent().map(|directory| directory.join(HELPER)));
    if let Some(helper) = sibling.filter(|path| path.is_file()) {
        return Some(helper);
    }
    env::split_paths(&env::var_os("PATH")?)
        .filter(|directory| directory.is_absolute())
        .map(|directory| directory.join(HELPER))
        .find(|path| path.is_file())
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

fn download(mut command: Command, cancel: &AtomicBool) -> Result<Vec<u8>, &'static str> {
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
    let (tx, rx) = mpsc::channel();
    thread::Builder::new()
        .name("bardwidth-youtube-output".into())
        .spawn(move || {
            let _ = tx.send(read_bounded(output, MAX_AUDIO_BYTES));
        })
        .map_err(|_| "Bardwidth could not open the yt-dlp output.")?;

    let mut data = None;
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
        if let Some(status) = running.0.try_wait().map_err(|_| UNAVAILABLE)? {
            if !status.success() {
                return Err(UNAVAILABLE);
            }
            if let Some(bytes) = data {
                return if bytes.is_empty() {
                    Err(UNAVAILABLE)
                } else {
                    Ok(bytes)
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
        let read = source
            .read(&mut buffer[..allowed])
            .map_err(|_| UNAVAILABLE)?;
        if read == 0 {
            return Ok(bytes);
        }
        let needed = bytes.len() + read;
        if needed > limit {
            return Err("This YouTube track exceeds the 24 MiB audio limit.");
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

#[cfg(test)]
mod tests {
    use super::*;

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
        assert_eq!(result.err().as_deref(), Some(CANCELLED));
    }
}
