//! Bardwidth v0.24.0 | How intense a song is and where its strong part begins, from its sound.

use realfft::{RealFftPlanner, RealToComplex, num_complex::Complex};
use std::sync::Arc;

const WINDOW: usize = 1024;
const FRAMES: usize = 50;
const BANDS: usize = 24;
const BRIGHT_BAND: usize = 15;
const LOWEST: f32 = 40.0;
const HIGHEST: f32 = 10_000.0;
/// Changes far below audible level are not attacks.
const QUIETEST: f32 = 1e-3;
/// A song is described in stretches of this many seconds.
const STEP: f32 = 2.0;
/// Fewer stretches than this are a jingle and not a part of a song.
const SHORTEST_PART: usize = 7;
/// How much more intense a part must be before a listener notices the difference.
const CLEAR_STEP: f32 = 0.7;

/// How intense a whole song is.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Measured {
    /// About -2 for a quiet drone and 2 for a dense, driving track.
    pub typical: f32,
    pub calmest: f32,
    pub strongest: f32,
}

impl Measured {
    pub fn valid(&self) -> bool {
        [self.typical, self.calmest, self.strongest]
            .iter()
            .all(|value| value.is_finite() && value.abs() <= 8.0)
            && self.calmest <= self.strongest
    }

    /// The same three steps that every moment of a game asks for.
    pub fn energy(&self) -> u8 {
        match self.typical {
            value if value < -0.55 => 0,
            value if value < 0.35 => 1,
            _ => 2,
        }
    }
}

/// How intense each stretch of a song is.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct SongMap {
    /// Smoothed over four stretches.
    intensity: Arc<[f32]>,
    /// The same stretches without smoothing, to find where a part really begins.
    exact: Arc<[f32]>,
    pub measured: Measured,
}

impl SongMap {
    pub fn is_empty(&self) -> bool {
        self.intensity.is_empty()
    }

    /// Where the first strong part begins, for a song that starts in the middle of a fight.
    /// A song that is strong from its start, or hardly changes, begins at zero.
    pub fn strong_opening(&self, at_least_left: f32) -> f32 {
        let Measured {
            calmest, strongest, ..
        } = self.measured;
        if self.is_empty() || strongest - calmest < CLEAR_STEP {
            return 0.0;
        }
        let early = SHORTEST_PART.min(self.intensity.len());
        let opening = self.intensity[..early].iter().sum::<f32>() / early as f32;
        if opening + CLEAR_STEP * 0.6 >= strongest {
            return 0.0;
        }
        let length = self.intensity.len() as f32 * STEP;
        let strong = |value: f32| value >= strongest - 0.45;
        let mut from = 0;
        while from < self.intensity.len() {
            if !strong(self.intensity[from]) {
                from += 1;
                continue;
            }
            let until = self.intensity[from..]
                .iter()
                .position(|value| !strong(*value))
                .map_or(self.intensity.len(), |count| from + count);
            if until - from >= SHORTEST_PART {
                // The smoothed curve rises before a part begins.
                let begins = (from..(from + 5).min(until))
                    .find(|index| strong(self.exact[*index]))
                    .unwrap_or(from);
                let start = begins as f32 * STEP;
                // Leave enough of the song to be worth starting.
                let enough = length - start >= (length * 0.35).max(at_least_left);
                return if enough { start } else { 0.0 };
            }
            from = until;
        }
        0.0
    }
}

/// Collects one value for each fiftieth of a second while a song is decoded once.
pub(crate) struct Listener {
    decimate: usize,
    gathered: usize,
    sum: f32,
    hop: usize,
    waiting: usize,
    buffer: Vec<f32>,
    cursor: usize,
    filled: usize,
    fft: Arc<dyn RealToComplex<f32>>,
    window: Vec<f32>,
    input: Vec<f32>,
    spectrum: Vec<Complex<f32>>,
    scratch: Vec<Complex<f32>>,
    edges: [(usize, usize); BANDS],
    previous: Option<[f32; BANDS]>,
    attack: Vec<f32>,
    loudness: Vec<f32>,
    brightness: Vec<f32>,
}

impl Listener {
    pub(crate) fn new(rate: u32) -> Option<Self> {
        if !(8_000..=192_000).contains(&rate) {
            return None;
        }
        let decimate = (rate as f32 / 22_050.0).round().max(1.0) as usize;
        let rate = rate as f32 / decimate as f32;
        let fft = RealFftPlanner::<f32>::new().plan_fft_forward(WINDOW);
        let mut edges = [(0, 0); BANDS];
        let bin = rate / WINDOW as f32;
        let last = WINDOW / 2;
        let edge = |band: usize| LOWEST * (HIGHEST / LOWEST).powf(band as f32 / BANDS as f32) / bin;
        for (band, range) in edges.iter_mut().enumerate() {
            let first = (edge(band).ceil() as usize).min(last - 1);
            let end = (edge(band + 1).ceil() as usize).clamp(first + 1, last);
            *range = (first, end);
        }
        let input = fft.make_input_vec();
        let spectrum = fft.make_output_vec();
        let scratch = fft.make_scratch_vec();
        Some(Self {
            decimate,
            gathered: 0,
            sum: 0.0,
            hop: (rate / FRAMES as f32).round().max(1.0) as usize,
            waiting: 0,
            buffer: vec![0.0; WINDOW],
            cursor: 0,
            filled: 0,
            fft,
            window: (0..WINDOW)
                .map(|index| {
                    let turn = std::f32::consts::TAU * index as f32 / (WINDOW - 1) as f32;
                    0.5 - 0.5 * turn.cos()
                })
                .collect(),
            input,
            spectrum,
            scratch,
            edges,
            previous: None,
            attack: Vec::new(),
            loudness: Vec::new(),
            brightness: Vec::new(),
        })
    }

    /// Add one frame, already mixed to a single channel.
    pub(crate) fn push(&mut self, sample: f32) {
        self.sum += sample;
        self.gathered += 1;
        if self.gathered < self.decimate {
            return;
        }
        self.buffer[self.cursor] = self.sum / self.decimate as f32;
        self.sum = 0.0;
        self.gathered = 0;
        self.cursor = (self.cursor + 1) % WINDOW;
        self.filled += 1;
        if self.filled < WINDOW {
            return;
        }
        if self.waiting == 0 {
            self.waiting = self.hop;
            self.measure();
        }
        self.waiting -= 1;
    }

    fn measure(&mut self) {
        let mut power = 0.0;
        for index in 0..WINDOW {
            let sample = self.buffer[(self.cursor + index) % WINDOW];
            power += sample * sample;
            self.input[index] = sample * self.window[index];
        }
        if self
            .fft
            .process_with_scratch(&mut self.input, &mut self.spectrum, &mut self.scratch)
            .is_err()
        {
            return;
        }
        let mut bands = [0.0_f32; BANDS];
        let (mut bright, mut total) = (0.0, 1e-6);
        for (band, (first, end)) in self.edges.iter().enumerate() {
            let energy = self.spectrum[*first..*end]
                .iter()
                .map(|value| value.norm_sqr())
                .sum::<f32>()
                / (end - first) as f32;
            total += energy;
            if band >= BRIGHT_BAND {
                bright += energy;
            }
            bands[band] = (energy + QUIETEST).log10();
        }
        let attack = self.previous.map_or(0.0, |previous| {
            bands
                .iter()
                .zip(previous)
                .map(|(now, before)| (now - before).clamp(0.0, 1.0))
                .sum::<f32>()
                / BANDS as f32
        });
        self.attack.push(attack);
        self.loudness
            .push(20.0 * ((power / WINDOW as f32).sqrt() + 1e-5).log10());
        self.brightness
            .push(10.0 * ((bright + 1e-9) / total).log10());
        self.previous = Some(bands);
    }

    pub(crate) fn finish(self) -> SongMap {
        let step = STEP as usize * FRAMES;
        if self.loudness.len() < step * SHORTEST_PART {
            return SongMap::default();
        }
        let loud = percentile(&self.loudness, 0.95);
        let exact: Vec<f32> = (0..self.loudness.len() / step)
            .map(|index| {
                let (mut level, mut attack, mut bright) = (0.0, 0.0, 0.0);
                for frame in index * step..(index + 1) * step {
                    level += self.loudness[frame];
                    // Sound that is far below the song's own level is not an attack.
                    let heard = ((self.loudness[frame] - loud + 30.0) / 30.0).clamp(0.0, 1.0);
                    attack += self.attack[frame] * heard;
                    bright += self.brightness[frame];
                }
                let count = step as f32;
                // Centers and widths come from 122 finished pieces in many styles.
                0.35 * (level / count + 18.7) / 3.9
                    + 0.45 * (attack / count * 100.0 - 11.2) / 2.0
                    + 0.20 * (bright / count + 25.7) / 5.7
            })
            .collect();
        let intensity: Vec<f32> = (0..exact.len())
            .map(|index| {
                let near = &exact[index.saturating_sub(1)..(index + 3).min(exact.len())];
                (near.iter().sum::<f32>() / near.len() as f32).clamp(-6.0, 6.0)
            })
            .collect();
        SongMap {
            measured: Measured {
                typical: percentile(&intensity, 0.5),
                calmest: percentile(&intensity, 0.12),
                strongest: percentile(&intensity, 0.88),
            },
            intensity: intensity.into(),
            exact: exact.into(),
        }
    }
}

fn percentile(values: &[f32], share: f32) -> f32 {
    let mut sorted = values.to_vec();
    sorted.sort_by(f32::total_cmp);
    sorted
        .get((sorted.len().saturating_sub(1) as f32 * share).round() as usize)
        .copied()
        .unwrap_or_default()
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    const RATE: u32 = 22_050;

    /// A chord, with full percussion in the seconds that `strong` marks.
    pub(crate) fn song(seconds: usize, bpm: f32, strong: impl Fn(f32) -> bool) -> SongMap {
        let mut listener = Listener::new(RATE).unwrap();
        for sample in samples(seconds, bpm, strong) {
            listener.push(sample);
        }
        listener.finish()
    }

    pub(crate) fn samples(
        seconds: usize,
        bpm: f32,
        strong: impl Fn(f32) -> bool,
    ) -> impl Iterator<Item = f32> {
        let beat = 60.0 / bpm;
        let mut noise = 0x1234_5678_u32;
        (0..seconds * RATE as usize).map(move |index| {
            let exact = index as f64 / f64::from(RATE);
            let position = (exact / f64::from(beat)) as f32;
            let since = position.fract() * beat;
            noise = noise.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            let hiss = (noise >> 16) as f32 / 32_768.0 - 1.0;
            let kick = (-since * 28.0).exp() * (since * 55.0 * std::f32::consts::TAU).sin();
            let half = (position * 2.0).fract() * beat * 0.5;
            let hat = (-half * 70.0).exp() * hiss;
            let pad = [220.0_f64, 277.2, 329.6]
                .iter()
                .map(|note| (exact * note * std::f64::consts::TAU).sin() as f32)
                .sum::<f32>()
                * 0.04;
            if strong(exact as f32) {
                pad * 1.6 + 0.5 * kick + 0.22 * hat
            } else {
                pad
            }
        })
    }

    #[test]
    fn a_song_for_a_fight_starts_at_its_strong_part() {
        let late = song(150, 100.0, |time| time >= 24.0);
        let start = late.strong_opening(60.0);
        assert!((22.0..=28.0).contains(&start), "{start}");
        // Strong from the beginning, or the same all the way through.
        let early = song(150, 100.0, |time| time < 90.0);
        assert_eq!(early.strong_opening(60.0), 0.0);
        assert_eq!(song(90, 100.0, |_| true).strong_opening(60.0), 0.0);
        assert_eq!(song(90, 100.0, |_| false).strong_opening(60.0), 0.0);
        assert_eq!(SongMap::default().strong_opening(60.0), 0.0);
        // Too little would be left of it.
        let end = song(150, 100.0, |time| time >= 110.0);
        assert_eq!(end.strong_opening(60.0), 0.0);
        // One short burst is not a part.
        let burst = song(150, 100.0, |time| {
            (20.0..26.0).contains(&time) || time >= 50.0
        });
        assert!((48.0..=54.0).contains(&burst.strong_opening(60.0)));
    }

    #[test]
    fn strong_and_quiet_music_measure_apart() {
        let quiet = song(60, 90.0, |_| false).measured;
        let strong = song(60, 140.0, |_| true).measured;
        assert!(strong.typical > quiet.typical + 1.0, "{strong:?} {quiet:?}");
        assert!(strong.valid() && quiet.valid());
        let energy = |typical| {
            Measured {
                typical,
                ..Measured::default()
            }
            .energy()
        };
        assert_eq!([-1.0, 0.0, 1.0].map(energy), [0, 1, 2]);
        assert!(
            !Measured {
                typical: f32::NAN,
                ..Measured::default()
            }
            .valid()
        );
    }

    #[test]
    fn a_jingle_or_an_odd_format_has_no_map() {
        let mut short = Listener::new(48_000).unwrap();
        (0..48_000 * 5).for_each(|_| short.push(0.1));
        assert!(short.finish().is_empty());
        assert!(Listener::new(4_000).is_none());
    }

    #[test]
    #[ignore = "Set BARDWIDTH_MUSIC_DIR to a folder with audio files"]
    fn real_songs_are_measured_quickly() {
        use rodio::Source;
        let folder = std::env::var("BARDWIDTH_MUSIC_DIR").unwrap();
        let mut files: Vec<_> = std::fs::read_dir(folder)
            .unwrap()
            .map(|entry| entry.unwrap().path())
            .collect();
        files.sort();
        for path in files {
            let Ok(source) = rodio::Decoder::try_from(std::fs::File::open(&path).unwrap()) else {
                continue;
            };
            let channels = usize::from(source.channels());
            let mut listener = Listener::new(source.sample_rate()).unwrap();
            let samples: Vec<f32> = source.collect();
            let began = std::time::Instant::now();
            for frame in samples.chunks_exact(channels) {
                listener.push(frame.iter().sum::<f32>() / channels as f32);
            }
            let map = listener.finish();
            println!(
                "{:<48} calm {:>5.2} typical {:>5.2} strong {:>5.2} energy {} strong part {:>5.1} {:>4} ms",
                path.file_name()
                    .unwrap()
                    .to_string_lossy()
                    .chars()
                    .take(48)
                    .collect::<String>(),
                map.measured.calmest,
                map.measured.typical,
                map.measured.strongest,
                map.measured.energy(),
                map.strong_opening(60.0),
                began.elapsed().as_millis()
            );
        }
    }
}
