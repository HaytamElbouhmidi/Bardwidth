//! Bardwidth v0.22.0 | Live audio levels for the player display, measured only while it is shown.

use std::sync::atomic::{AtomicBool, AtomicU32, AtomicUsize, Ordering::Relaxed};

pub(crate) const BANDS: usize = 48;
const WINDOW: usize = 2_048;
const LOWEST: f32 = 45.0;
const HIGHEST: f32 = 15_000.0;
/// Decibels below full scale that reach the bottom and the top of the display.
const FLOOR: f32 = -62.0;
const CEILING: f32 = -14.0;

static ACTIVE: AtomicBool = AtomicBool::new(false);
static RATE: AtomicU32 = AtomicU32::new(48_000);
static CURSOR: AtomicUsize = AtomicUsize::new(0);
static SAMPLES: [AtomicU32; WINDOW] = [const { AtomicU32::new(0) }; WINDOW];

/// Turn the tap on only while a visible, focused window draws it.
pub(crate) fn set_active(active: bool) {
    if ACTIVE.swap(active, Relaxed) && !active {
        for sample in &SAMPLES {
            sample.store(0, Relaxed);
        }
    }
}

/// Called with short blocks from the audio thread. It never locks, allocates or waits.
pub(crate) fn push(block: &[f32], channels: u16, rate: u32) {
    if !ACTIVE.load(Relaxed) || channels == 0 {
        return;
    }
    RATE.store(rate, Relaxed);
    let scale = 1.0 / f32::from(channels);
    let mut cursor = CURSOR.load(Relaxed);
    for frame in block.chunks_exact(usize::from(channels)) {
        let mono = frame.iter().sum::<f32>() * scale;
        SAMPLES[cursor % WINDOW].store(mono.to_bits(), Relaxed);
        cursor = cursor.wrapping_add(1);
    }
    CURSOR.store(cursor, Relaxed);
}

/// Smoothed bars that rise quickly and settle slowly, with a falling marker for recent peaks.
pub(crate) struct Spectrum {
    levels: [f32; BANDS],
    peaks: [f32; BANDS],
}

impl Default for Spectrum {
    fn default() -> Self {
        Self {
            levels: [0.0; BANDS],
            peaks: [0.0; BANDS],
        }
    }
}

impl Spectrum {
    pub(crate) fn levels(&self) -> &[f32; BANDS] {
        &self.levels
    }

    pub(crate) fn peaks(&self) -> &[f32; BANDS] {
        &self.peaks
    }

    pub(crate) fn settled(&self) -> bool {
        self.levels
            .iter()
            .chain(&self.peaks)
            .all(|level| *level < 0.004)
    }

    /// Show a plausible song in screenshots, where no audio device exists.
    #[cfg(test)]
    pub(crate) fn rehearse(&mut self, time: f32) {
        let target = std::array::from_fn(|band| {
            let place = band as f32 / BANDS as f32;
            let beat = (1.0 - (time * 2.1).fract()).powi(3) * (1.0 - place).powi(2);
            let voice = (-((place - 0.42) * 5.0).powi(2)).exp() * (0.6 + 0.4 * (time * 3.7).sin());
            let air = 0.16 + 0.1 * (time * 8.3 + band as f32 * 1.9).sin();
            let detail = 0.12 * (time * 5.3 + band as f32 * 2.4).sin();
            (0.34 * beat + 0.46 * voice + air + detail + 0.2 * (1.0 - place)).clamp(0.02, 1.0)
        });
        self.approach(1.0 / 30.0, target);
    }

    /// Move toward the current audio, or toward silence when nothing plays.
    pub(crate) fn update(&mut self, seconds: f32, playing: bool) {
        let target = if playing {
            let cursor = CURSOR.load(Relaxed);
            let mut window = [0.0_f32; WINDOW];
            for (index, sample) in window.iter_mut().enumerate() {
                *sample = f32::from_bits(SAMPLES[(cursor + index) % WINDOW].load(Relaxed));
            }
            bands(&mut window, RATE.load(Relaxed) as f32)
        } else {
            [0.0; BANDS]
        };
        self.approach(seconds, target);
    }

    fn approach(&mut self, seconds: f32, target: [f32; BANDS]) {
        let seconds = seconds.clamp(0.0, 0.25);
        for ((level, peak), target) in self.levels.iter_mut().zip(&mut self.peaks).zip(target) {
            let speed = if target > *level { 26.0 } else { 7.0 };
            *level += (target - *level) * (1.0 - (-seconds * speed).exp());
            *peak = (*peak - 0.42 * seconds).max(*level);
        }
    }
}

/// The horizontal place of a frequency, from 0 at the lowest band to 1 at the highest.
pub(crate) fn place(frequency: f32) -> f32 {
    ((frequency / LOWEST).ln() / (HIGHEST / LOWEST).ln()).clamp(0.0, 1.0)
}

fn bands(window: &mut [f32; WINDOW], rate: f32) -> [f32; BANDS] {
    use std::f32::consts::TAU;
    for (index, sample) in window.iter_mut().enumerate() {
        *sample *= 0.5 - 0.5 * (TAU * index as f32 / WINDOW as f32).cos();
    }
    let mut imaginary = [0.0_f32; WINDOW];
    transform(window, &mut imaginary);
    let width = rate / WINDOW as f32;
    let step = (HIGHEST.min(rate * 0.45) / LOWEST).powf(1.0 / BANDS as f32);
    std::array::from_fn(|band| {
        let low = LOWEST * step.powi(band as i32);
        let first = (low / width).floor().max(1.0) as usize;
        let last = ((low * step / width).ceil() as usize).clamp(first + 1, WINDOW / 2);
        let peak = (first..last)
            .map(|bin| window[bin].hypot(imaginary[bin]))
            .fold(0.0_f32, f32::max);
        // The window halves the level. Music also carries less energy at high frequencies.
        let level = 20.0 * (peak * 4.0 / WINDOW as f32).max(1e-6).log10();
        let tilt = 14.0 * band as f32 / BANDS as f32;
        ((level + tilt - FLOOR) / (CEILING - FLOOR)).clamp(0.0, 1.0)
    })
}

/// An in-place radix-2 transform. The window length is a power of two.
fn transform(real: &mut [f32; WINDOW], imaginary: &mut [f32; WINDOW]) {
    use std::f32::consts::TAU;
    let mut reversed = 0;
    for index in 1..WINDOW {
        let mut bit = WINDOW >> 1;
        while reversed & bit != 0 {
            reversed ^= bit;
            bit >>= 1;
        }
        reversed |= bit;
        if index < reversed {
            real.swap(index, reversed);
            imaginary.swap(index, reversed);
        }
    }
    let mut size = 2;
    while size <= WINDOW {
        let (sine, cosine) = (-TAU / size as f32).sin_cos();
        for start in (0..WINDOW).step_by(size) {
            let (mut turn_real, mut turn_imaginary) = (1.0_f32, 0.0_f32);
            for offset in 0..size / 2 {
                let (a, b) = (start + offset, start + offset + size / 2);
                let moved_real = real[b] * turn_real - imaginary[b] * turn_imaginary;
                let moved_imaginary = real[b] * turn_imaginary + imaginary[b] * turn_real;
                real[b] = real[a] - moved_real;
                imaginary[b] = imaginary[a] - moved_imaginary;
                real[a] += moved_real;
                imaginary[a] += moved_imaginary;
                let next = turn_real * cosine - turn_imaginary * sine;
                turn_imaginary = turn_real * sine + turn_imaginary * cosine;
                turn_real = next;
            }
        }
        size <<= 1;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Mutex;

    static TAP: Mutex<()> = Mutex::new(());

    fn tone(frequency: f32, level: f32) -> [f32; WINDOW] {
        std::array::from_fn(|index| {
            (std::f32::consts::TAU * frequency * index as f32 / 48_000.0).sin() * level
        })
    }

    #[test]
    fn a_tone_lights_its_own_band_and_silence_lights_none() {
        for (frequency, near) in [(110.0, 7), (1_000.0, 25), (8_000.0, 42)] {
            let levels = bands(&mut tone(frequency, 0.5), 48_000.0);
            let loudest = (0..BANDS)
                .max_by(|a, b| levels[*a].total_cmp(&levels[*b]))
                .unwrap();
            assert!(
                loudest.abs_diff(near) <= 2,
                "{frequency} Hz in band {loudest}"
            );
            assert!(levels[loudest] > 0.8);
            assert!(levels[if near > 20 { 2 } else { 40 }] < 0.35);
        }
        assert!(
            bands(&mut [0.0; WINDOW], 48_000.0)
                .iter()
                .all(|level| *level < 0.25)
        );
    }

    #[test]
    fn the_tap_is_silent_until_the_display_asks_for_it() {
        let _guard = TAP.lock().unwrap();
        set_active(false);
        let stereo: Vec<f32> = tone(440.0, 0.6).iter().flat_map(|s| [*s, *s]).collect();
        push(&stereo, 2, 48_000);
        assert!(SAMPLES.iter().all(|sample| sample.load(Relaxed) == 0));
        set_active(true);
        for _ in 0..2 {
            push(&stereo, 2, 48_000);
        }
        let mut display = Spectrum::default();
        for _ in 0..20 {
            display.update(1.0 / 30.0, true);
        }
        assert!(display.levels().iter().any(|level| *level > 0.6));
        assert!(!display.settled());
        for _ in 0..90 {
            display.update(1.0 / 30.0, false);
        }
        assert!(display.settled(), "a paused display comes to rest");
        push(&[0.5; 4], 0, 48_000);
        set_active(false);
        assert!(SAMPLES.iter().all(|sample| sample.load(Relaxed) == 0));
    }
}
