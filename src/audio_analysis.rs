//! Bardwidth v0.24.0 | Local, bounded fingerprints, track levels, waveforms and song maps.

use crate::{
    audio::AudioLevel,
    song_map::{Listener, SongMap},
};
use rodio::{Decoder, Source};
use rusty_chromaprint::{Configuration, Fingerprinter};
use serde::{Deserialize, Serialize};
use std::{
    collections::BTreeSet,
    fs::File,
    path::Path,
    sync::{
        Arc, Mutex, MutexGuard,
        atomic::{AtomicBool, Ordering},
    },
    time::{Duration, Instant},
};

const FINGERPRINT_SECONDS: u64 = 60;
const LEVEL_SECONDS: u64 = 600;
const ANALYSIS_BUDGET: Duration = Duration::from_secs(2);
const MAX_WORDS: usize = 512;
const MIN_WORDS: usize = 220;
pub(crate) const WAVEFORM_BARS: usize = 160;
static ANALYSIS_WORKER: Mutex<()> = Mutex::new(());

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct Analysis {
    pub level: AudioLevel,
    pub recording: Option<RecordingSignature>,
    /// Loudness across the song for the timeline. Measured again instead of stored.
    #[serde(skip)]
    pub waveform: Arc<[u8]>,
    /// How intense the song is from part to part. Measured again as well.
    #[serde(skip)]
    pub map: Arc<SongMap>,
}

/// Reduce block levels to a fixed number of bars, relative to the loudest part of the song.
/// Bars past the measured part stay empty when a long song exceeds the time budget.
fn waveform(blocks: &[f32], coverage: f32) -> Arc<[u8]> {
    let measured = (WAVEFORM_BARS as f32 * coverage.clamp(0.0, 1.0)).round() as usize;
    if measured < 8 || blocks.len() < measured / 2 {
        return Arc::default();
    }
    let loudest = blocks.iter().copied().fold(0.0_f32, f32::max);
    if loudest <= 0.000_1 {
        return Arc::default();
    }
    (0..WAVEFORM_BARS)
        .map(|bar| {
            if bar >= measured {
                return 0;
            }
            let start = (bar * blocks.len() / measured).min(blocks.len() - 1);
            let end = ((bar + 1) * blocks.len() / measured).max(start + 1);
            let part = &blocks[start..end.min(blocks.len())];
            let mean = part.iter().sum::<f32>() / part.len().max(1) as f32;
            ((mean / loudest).powf(0.8) * 255.0).round() as u8
        })
        .collect()
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct RecordingSignature {
    version: u8,
    words: Vec<u32>,
    duration: Option<f32>,
}

impl RecordingSignature {
    pub fn valid(&self) -> bool {
        self.version == 1
            && (MIN_WORDS..=MAX_WORDS).contains(&self.words.len())
            && self
                .duration
                .is_none_or(|duration| duration.is_finite() && duration >= 30.)
            && self.words.iter().copied().collect::<BTreeSet<_>>().len() >= 32
    }

    pub fn matches(&self, other: &Self) -> bool {
        if !self.valid() || !other.valid() {
            return false;
        }
        if let (Some(a), Some(b)) = (self.duration, other.duration)
            && (a - b).abs() > 3.0_f32.max(a.min(b) * 0.015)
        {
            return false;
        }
        // Compare the whole measured excerpt with only a small intro offset.
        // A short shared motif or a silent introduction cannot establish identity.
        for offset in -16_i32..=16 {
            let a = &self.words[offset.max(0) as usize..];
            let b = &other.words[(-offset).max(0) as usize..];
            let count = a.len().min(b.len());
            if count < MIN_WORDS || count * 10 < self.words.len().max(other.words.len()) * 9 {
                continue;
            }
            let mut total = 0_u32;
            let mut strong = 0_usize;
            for (x, y) in a.iter().zip(b).take(count) {
                let difference = (x ^ y).count_ones();
                total += difference;
                strong += usize::from(difference <= 5);
            }
            if total <= count as u32 * 2 && strong * 100 >= count * 93 {
                return true;
            }
        }
        false
    }
}

pub fn local(path: &Path, cancel: &AtomicBool) -> Result<Analysis, String> {
    if cancel.load(Ordering::Relaxed) {
        return Ok(Analysis::default());
    }
    let file = File::open(path).map_err(|error| format!("Could not open the track. {error}"))?;
    if cancel.load(Ordering::Relaxed) {
        return Ok(Analysis::default());
    }
    let source = Decoder::try_from(file)
        .map_err(|error| format!("Could not read this audio format. {error}"))?;
    if source.channels() == 0 || source.sample_rate() == 0 {
        return Err("The track has an invalid audio format.".into());
    }
    let Some(_guard) = acquire_worker(cancel, ANALYSIS_BUDGET) else {
        return Ok(Analysis::default());
    };
    Ok(analyze_source(source, cancel, ANALYSIS_BUDGET))
}

/// How energetic a file sounds, from one minute out of its middle part. Reading all of it takes
/// four times as long and hardly ever changes the answer.
pub fn energy(path: &Path, cancel: &AtomicBool) -> Option<u8> {
    const MINUTE: usize = 60;
    crate::system_context::work_in_the_background();
    let open = || Decoder::try_from(File::open(path).ok()?).ok();
    let mut source = open()?;
    if let Some(length) = source.total_duration()
        && length > Duration::from_secs(100)
        && source.try_seek(length.mul_f32(0.3)).is_err()
    {
        source = open()?;
    }
    let (channels, rate) = (usize::from(source.channels()), source.sample_rate());
    if channels == 0 || channels > 8 {
        return None;
    }
    let mut listener = Listener::new(rate)?;
    let _guard = acquire_worker(cancel, ANALYSIS_BUDGET)?;
    let started = Instant::now();
    for frame in 0..rate as usize * MINUTE {
        if frame % 8192 == 0
            && (cancel.load(Ordering::Relaxed) || started.elapsed() >= ANALYSIS_BUDGET)
        {
            return None;
        }
        let mut mixed = 0.0;
        let mut ended = false;
        for _ in 0..channels {
            match source.next() {
                Some(sample) if sample.is_finite() => mixed += sample,
                Some(_) => return None,
                None => ended = true,
            }
        }
        if ended {
            break;
        }
        listener.push(mixed / channels as f32);
    }
    let map = listener.finish();
    (!map.is_empty() && map.measured.valid()).then(|| map.measured.energy())
}

fn acquire_worker(cancel: &AtomicBool, budget: Duration) -> Option<MutexGuard<'static, ()>> {
    let waiting = Instant::now();
    loop {
        if cancel.load(Ordering::Relaxed) {
            return None;
        }
        match ANALYSIS_WORKER.try_lock() {
            Ok(guard) => return Some(guard),
            Err(_) if waiting.elapsed() >= budget => {
                return None;
            }
            Err(_) => std::thread::sleep(Duration::from_millis(10)),
        }
    }
}

pub fn analyze(source: impl Source<Item = f32>, cancel: &AtomicBool) -> Analysis {
    analyze_with_budget(source, cancel, ANALYSIS_BUDGET)
}

fn analyze_with_budget(
    source: impl Source<Item = f32>,
    cancel: &AtomicBool,
    budget: Duration,
) -> Analysis {
    let Some(_guard) = acquire_worker(cancel, budget) else {
        return Analysis::default();
    };
    analyze_source(source, cancel, budget)
}

fn analyze_source(
    mut source: impl Source<Item = f32>,
    cancel: &AtomicBool,
    budget: Duration,
) -> Analysis {
    let started = Instant::now();
    let channels = u32::from(source.channels());
    let rate = source.sample_rate();
    if channels == 0 || channels > 8 || !(8000..=192000).contains(&rate) {
        return Analysis::default();
    }
    let duration = source
        .total_duration()
        .map(|duration| duration.as_secs_f32());
    let mut printer = Fingerprinter::new(&Configuration::preset_test2());
    if printer.start(rate, channels).is_err() {
        return Analysis::default();
    }
    let limit = u64::from(rate) * u64::from(channels) * LEVEL_SECONDS;
    let fingerprint_limit = u64::from(rate) * u64::from(channels) * FINGERPRINT_SECONDS;
    let mut count = 0_u64;
    let mut sum = 0_f64;
    let mut peak = 0_f32;
    let mut complete = false;
    let mut chunk = Vec::with_capacity(8192);
    let mut blocks = Vec::new();
    let mut listener = Listener::new(rate);
    let (mut mixed, mut gathered) = (0.0_f32, 0_u32);
    while count < limit && started.elapsed() < budget && !cancel.load(Ordering::Relaxed) {
        chunk.clear();
        let chunk_end = (count + 8192).min(limit);
        let (block_start, block_sum) = (count, sum);
        while count < chunk_end {
            let Some(sample) = source.next() else {
                complete = true;
                break;
            };
            if !sample.is_finite() {
                return Analysis::default();
            }
            peak = peak.max(sample.abs());
            sum += f64::from(sample) * f64::from(sample);
            if count < fingerprint_limit {
                chunk.push((sample.clamp(-1., 1.) * 32767.).round() as i16);
            }
            mixed += sample;
            gathered += 1;
            if gathered == channels {
                if let Some(listener) = &mut listener {
                    listener.push(mixed / channels as f32);
                }
                (mixed, gathered) = (0.0, 0);
            }
            count += 1;
        }
        if !chunk.is_empty() {
            printer.consume(&chunk);
        }
        if count > block_start {
            blocks.push(((sum - block_sum) / (count - block_start) as f64).sqrt() as f32);
        }
        if complete {
            break;
        }
    }
    if cancel.load(Ordering::Relaxed) || count == 0 {
        return Analysis::default();
    }
    printer.finish();
    let measured = count as f32 / (rate * channels) as f32;
    let coverage = match duration {
        _ if complete => 1.0,
        Some(duration) if duration > 0.0 => measured / duration,
        _ => 0.0,
    };
    let map = listener.map(Listener::finish).unwrap_or_default();
    let signature = RecordingSignature {
        version: 1,
        words: printer
            .fingerprint()
            .iter()
            .take(MAX_WORDS)
            .copied()
            .collect(),
        duration,
    };
    Analysis {
        level: AudioLevel {
            rms: (sum / count as f64).sqrt() as f32,
            peak,
            complete,
            frames: count / u64::from(channels),
        },
        recording: (peak > 0.001 && signature.valid()).then_some(signature),
        waveform: waveform(&blocks, coverage),
        map: Arc::new(map),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use rodio::buffer::SamplesBuffer;

    #[test]
    fn a_waveform_follows_loudness_and_leaves_unmeasured_time_empty() {
        let blocks: Vec<f32> = (0..640).map(|i| if i < 320 { 0.1 } else { 0.4 }).collect();
        let full = waveform(&blocks, 1.0);
        assert_eq!(full.len(), WAVEFORM_BARS);
        assert!(full[10] < 100 && full[150] == 255);
        let half = waveform(&blocks, 0.5);
        assert!(half[79] == 255 && half[81..].iter().all(|bar| *bar == 0));
        assert!(waveform(&[], 1.0).is_empty());
        assert!(waveform(&[0.0; 400], 1.0).is_empty());
        assert!(waveform(&[0.2; 400], 0.0).is_empty());
        let stored = serde_json::to_string(&Analysis {
            waveform: full,
            ..Analysis::default()
        })
        .unwrap();
        assert!(!stored.contains("waveform"));
    }

    fn analyze_fixture(source: impl Source<Item = f32>, cancel: &AtomicBool) -> Analysis {
        // These regressions check fingerprint correctness in an unoptimized test build.
        // The controlled release workload measures the production two-second budget.
        analyze_with_budget(source, cancel, Duration::from_secs(60))
    }

    fn music(gain: f32, variant: u32) -> SamplesBuffer {
        let rate = 11025;
        let notes = [220_f32, 329.63, 261.63, 392., 293.66, 440., 349.23, 523.25];
        let samples = (0..rate * 40)
            .map(|frame| {
                let time = frame as f32 / rate as f32;
                let note = notes[((frame / (rate / 3) + variant * 3) as usize) % notes.len()];
                let envelope = 0.5 + 0.5 * (time * (1.7 + variant as f32 * 0.4)).sin();
                gain * (envelope * (time * note * std::f32::consts::TAU).sin()
                    + 0.25
                        * (time * (note * 1.5 + variant as f32 * 17.) * std::f32::consts::TAU)
                            .sin())
            })
            .collect::<Vec<_>>();
        SamplesBuffer::new(1, rate, samples)
    }

    #[test]
    fn recording_match_survives_volume_change_and_rejects_different_music() {
        let cancel = AtomicBool::new(false);
        let a = analyze_fixture(music(0.4, 0), &cancel).recording.unwrap();
        let b = analyze_fixture(music(0.15, 0), &cancel).recording.unwrap();
        let c = analyze_fixture(music(0.4, 1), &cancel).recording.unwrap();
        assert!(a.matches(&b));
        assert!(!a.matches(&c));
        let restored: RecordingSignature =
            serde_json::from_str(&serde_json::to_string(&a).unwrap()).unwrap();
        assert!(restored.matches(&b));
    }

    #[test]
    fn silence_short_audio_and_cancelled_work_never_claim_a_recording() {
        let cancel = AtomicBool::new(false);
        let silent = analyze_fixture(SamplesBuffer::new(1, 11025, vec![0.; 11025 * 35]), &cancel);
        assert!(silent.recording.is_none());
        assert!(silent.level.complete);
        assert_eq!(silent.level.peak, 0.);
        let short = analyze_fixture(SamplesBuffer::new(1, 11025, vec![0.1; 11025]), &cancel);
        assert!(short.recording.is_none());
        cancel.store(true, Ordering::Relaxed);
        assert_eq!(analyze(music(0.4, 0), &cancel).level.frames, 0);
    }
}
