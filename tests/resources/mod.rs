//! Bardwidth v0.20.0 | Controlled queue, history and audio-analysis resource workload.
//!
//! This workload does not capture a display, open an audio device or use the network.
//! Its measurements describe this fixture run and do not predict gameplay frame rates.

use super::*;
use rodio::{Source, buffer::SamplesBuffer};
use std::sync::atomic::AtomicUsize;

const SONGS: usize = 5_000;
const SELECTIONS: usize = 1_000;
const HISTORY_LENGTH: usize = 12;
const PERSISTENT_HISTORY_LENGTH: usize = 1_024;
const AUDIO_RATE: u32 = 11_025;
const AUDIO_SECONDS: u32 = 40;
const CANCEL_AFTER_FRAMES: usize = 4_096;

fn fixture_catalog() -> Catalog {
    let mut db = Catalog::default();
    db.set_mode(SourceMode::Personal);
    db.merge(
        (0..SONGS)
            .map(|index| Track {
                id: format!("resource-fixture-{index:05}"),
                title: format!("Fixture composition {index:05}"),
                artist: format!("Fixture artist {:03}", index % 97),
                album: format!("Fixture album {:03}", index % 211),
                genre: ["Ambient", "Electronic", "Orchestral"][index % 3].into(),
                energy: (index % 3) as u8,
                mood_override: Some(Mood::ALL[1 + (index / 3) % (Mood::ALL.len() - 1)]),
                duration_secs: 180.,
                path: PathBuf::from(format!("/bardwidth-resource-fixtures/{index:05}.flac")),
                ..Track::default()
            })
            .collect(),
    );
    assert_eq!(db.visible.len(), SONGS);
    let recordings: BTreeSet<_> = db
        .songs
        .iter()
        .map(|song| db.recording_key(&song.id).unwrap())
        .collect();
    assert_eq!(recordings.len(), SONGS);
    db
}

fn fixture_music() -> SamplesBuffer {
    let notes = [220_f32, 329.63, 261.63, 392., 293.66, 440., 349.23, 523.25];
    let samples = (0..AUDIO_RATE * AUDIO_SECONDS)
        .map(|frame| {
            let time = frame as f32 / AUDIO_RATE as f32;
            let note = notes[((frame / (AUDIO_RATE / 3)) as usize) % notes.len()];
            let envelope = 0.5 + 0.5 * (time * 1.7).sin();
            0.4 * (envelope * (time * note * std::f32::consts::TAU).sin()
                + 0.25 * (time * note * 1.5 * std::f32::consts::TAU).sin())
        })
        .collect::<Vec<_>>();
    SamplesBuffer::new(1, AUDIO_RATE, samples)
}

struct CancellingSource<'a> {
    source: SamplesBuffer,
    cancel: &'a AtomicBool,
    consumed: &'a AtomicUsize,
}

impl Iterator for CancellingSource<'_> {
    type Item = f32;

    fn next(&mut self) -> Option<Self::Item> {
        let sample = self.source.next()?;
        if self.consumed.fetch_add(1, Ordering::Relaxed) + 1 == CANCEL_AFTER_FRAMES {
            self.cancel.store(true, Ordering::Relaxed);
        }
        Some(sample)
    }
}

impl Source for CancellingSource<'_> {
    fn current_span_len(&self) -> Option<usize> {
        self.source.current_span_len()
    }

    fn channels(&self) -> u16 {
        self.source.channels()
    }

    fn sample_rate(&self) -> u32 {
        self.source.sample_rate()
    }

    fn total_duration(&self) -> Option<Duration> {
        self.source.total_duration()
    }
}

fn milliseconds(duration: Duration) -> f64 {
    duration.as_secs_f64() * 1_000.
}

fn distribution(mut samples: Vec<Duration>) -> serde_json::Value {
    samples.sort_unstable();
    assert!(!samples.is_empty());
    let percentile = |percent: usize| {
        let rank = (samples.len() * percent).div_ceil(100).saturating_sub(1);
        milliseconds(samples[rank.min(samples.len() - 1)])
    };
    serde_json::json!({
        "samples": samples.len(),
        "median_ms": percentile(50),
        "p95_ms": percentile(95),
        "maximum_ms": milliseconds(*samples.last().unwrap())
    })
}

fn process_peak_rss_kib() -> Option<u64> {
    #[cfg(target_os = "linux")]
    {
        fs::read_to_string("/proc/self/status")
            .ok()?
            .lines()
            .find_map(|line| line.strip_prefix("VmHWM:"))?
            .split_whitespace()
            .next()?
            .parse()
            .ok()
    }
    #[cfg(not(target_os = "linux"))]
    {
        None
    }
}

#[test]
#[ignore = "Controlled resource workload. Run separately with --release and --test-threads=1"]
// An explicit release guard prevents publishing misleading debug-profile timings.
#[allow(clippy::assertions_on_constants)]
fn controlled_queue_history_and_audio_resources() {
    assert!(
        !cfg!(debug_assertions),
        "Run this measurement with cargo test --release"
    );
    let process_peak_before_kib = process_peak_rss_kib();
    let workload_started = Instant::now();
    let setup_started = Instant::now();
    let mut db = fixture_catalog();
    let setup_time = setup_started.elapsed();
    let mut history = VecDeque::new();
    let mut selected_ids = BTreeSet::new();
    let mut selection_times = Vec::with_capacity(SELECTIONS);
    let mut queue_times = Vec::with_capacity(SELECTIONS);
    let mut history_times = Vec::with_capacity(SELECTIONS);
    let mut explicit_requests = 0_usize;
    let simulation_started = Instant::now();

    for index in 0..SELECTIONS {
        let scene = Situation::ALL[(index / 20) % Situation::ALL.len()];
        let rule = scene.default_rule(GameGenre::Moba);
        let queue_started = Instant::now();
        let queue = db.preview_for_situation(
            rule,
            Some(scene),
            &history,
            &BTreeSet::new(),
            AUTO_QUEUE_LENGTH,
        );
        queue_times.push(queue_started.elapsed());
        let queue_keys: BTreeSet<_> = queue
            .iter()
            .map(|id| db.recording_key(id).unwrap())
            .collect();
        assert_eq!(queue_keys.len(), AUTO_QUEUE_LENGTH);

        if index % 25 == 0 {
            db.queue(queue[0].clone(), true);
            explicit_requests += 1;
        }
        let selection_started = Instant::now();
        let song = db
            .pick_for_situation(rule, Some(scene), &history, &BTreeSet::new())
            .unwrap();
        let id = song.id.clone();
        selection_times.push(selection_started.elapsed());
        assert_eq!(id, queue[0]);
        let explicit = db.active_requests().any(|request| request.id == id);
        assert!(
            explicit
                || !db.automatic_repeat_blocked(
                    song,
                    rule,
                    Some(scene),
                    &history,
                    &BTreeSet::new(),
                )
        );
        selected_ids.insert(id.clone());

        // A played song stays in repeat history when the next action is Skip.
        let history_started = Instant::now();
        db.played(&id);
        history.retain(|previous| previous != &id);
        history.push_front(id);
        history.truncate(HISTORY_LENGTH);
        history_times.push(history_started.elapsed());
        assert!(db.requests.is_empty());
    }
    let simulation_time = simulation_started.elapsed();

    let snapshot = serde_json::to_value(db.snapshot_for_storage()).unwrap();
    let saved_recent = snapshot["recent"].as_array().unwrap().len();
    assert_eq!(
        saved_recent,
        selected_ids.len().min(PERSISTENT_HISTORY_LENGTH)
    );
    assert_eq!(snapshot["play_sequence"].as_u64(), Some(SELECTIONS as u64));
    assert_eq!(snapshot["songs"].as_array().unwrap().len(), SONGS);
    let snapshot_bytes = serde_json::to_vec(&snapshot).unwrap().len();
    drop(snapshot);

    let source = fixture_music();
    let cancel = AtomicBool::new(false);
    let audio_started = Instant::now();
    let analysis = crate::audio_analysis::analyze(source, &cancel);
    let audio_time = audio_started.elapsed();
    assert!(analysis.level.frames > 0);
    assert!(analysis.level.rms.is_finite());

    let consumed = AtomicUsize::new(0);
    let source = CancellingSource {
        source: fixture_music(),
        cancel: &cancel,
        consumed: &consumed,
    };
    let cancelled_started = Instant::now();
    let cancelled = crate::audio_analysis::analyze(source, &cancel);
    let cancelled_time = cancelled_started.elapsed();
    assert!(cancel.load(Ordering::Relaxed));
    assert_eq!(cancelled.level.frames, 0);
    assert!(cancelled.recording.is_none());

    let report = serde_json::json!({
        "version": env!("CARGO_PKG_VERSION"),
        "scope": "Controlled local fixture workload. No network, playback device or screen capture. No gameplay frame-rate claim.",
        "platform": std::env::consts::OS,
        "architecture": std::env::consts::ARCH,
        "profile": "release",
        "fixture_songs": SONGS,
        "simulated_selections": SELECTIONS,
        "simulated_skips": SELECTIONS / 2,
        "simulation_note": "Logical completion and Skip both record a played song. No audio playback is timed.",
        "distinct_selected_recordings": selected_ids.len(),
        "explicit_next_requests": explicit_requests,
        "queue_length": AUTO_QUEUE_LENGTH,
        "preview_policy": "The production batch API freezes current eligibility and repeat exclusions before ranking provisional suggestions.",
        "queue_refill": distribution(queue_times),
        "song_selection": distribution(selection_times),
        "history_update": distribution(history_times),
        "setup_ms": milliseconds(setup_time),
        "simulation_elapsed_ms": milliseconds(simulation_time),
        "elapsed_ms": milliseconds(workload_started.elapsed()),
        "persistent_history_entries": saved_recent,
        "persistent_history_limit": PERSISTENT_HISTORY_LENGTH,
        "repeat_policy": "Automatic starts use the current context pool and a maximum 64-recording exclusion window. Explicit requests retain priority. No wall-clock history expiry.",
        "short_history_entries": history.len(),
        "serialized_snapshot_bytes": snapshot_bytes,
        "audio_analysis": {
            "source_rate_hz": AUDIO_RATE,
            "source_channels": 1,
            "source_seconds": AUDIO_SECONDS,
            "elapsed_ms": milliseconds(audio_time),
            "frames_analyzed": analysis.level.frames,
            "source_completed": analysis.level.complete,
            "recording_signature": analysis.recording.is_some(),
            "cancelled_elapsed_ms": milliseconds(cancelled_time),
            "cancellation_requested_after_frames": CANCEL_AFTER_FRAMES,
            "cancelled_source_frames_consumed": consumed.load(Ordering::Relaxed),
            "cancelled_result_frames": cancelled.level.frames
        },
        "process_peak_before_kib": process_peak_before_kib,
        "process_peak_after_kib": process_peak_rss_kib(),
        "memory_note": "Linux VmHWM is the process lifetime peak, including fixture construction and JSON snapshot validation. It is not incremental app memory. Other platforms report null."
    });
    let output = serde_json::to_string_pretty(&report).unwrap();
    if let Some(path) = std::env::var_os("BARDWIDTH_RESOURCE_REPORT") {
        fs::write(path, &output).unwrap();
    }
    println!("{output}");
}
