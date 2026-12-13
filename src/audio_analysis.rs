//! Bardwidth v0.18.0 | Local, bounded recording fingerprints and static track levels.

use crate::audio::AudioLevel;
use rodio::{Decoder, Source};
use rusty_chromaprint::{Configuration, Fingerprinter};
use serde::{Deserialize, Serialize};
use std::{
    collections::BTreeSet,
    fs::File,
    path::Path,
    sync::{
        Mutex, MutexGuard,
        atomic::{AtomicBool, Ordering},
    },
    time::{Duration, Instant},
};

const FINGERPRINT_SECONDS: u64 = 60;
const LEVEL_SECONDS: u64 = 600;
const ANALYSIS_BUDGET: Duration = Duration::from_secs(2);
const MAX_WORDS: usize = 512;
const MIN_WORDS: usize = 220;
static ANALYSIS_WORKER: Mutex<()> = Mutex::new(());

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct Analysis {
    pub level: AudioLevel,
    pub recording: Option<RecordingSignature>,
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
    while count < limit && started.elapsed() < budget && !cancel.load(Ordering::Relaxed) {
        chunk.clear();
        let chunk_end = (count + 8192).min(limit);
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
            count += 1;
        }
        if !chunk.is_empty() {
            printer.consume(&chunk);
        }
        if complete {
            break;
        }
    }
    if cancel.load(Ordering::Relaxed) || count == 0 {
        return Analysis::default();
    }
    printer.finish();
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
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use rodio::buffer::SamplesBuffer;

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
