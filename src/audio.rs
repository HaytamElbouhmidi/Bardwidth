//! Bardwidth v0.14.0 | Seekable playback and sample-clocked, equal-power crossfades.

use crate::youtube::Clip;
use rodio::cpal::traits::HostTrait;
use rodio::mixer::{Mixer, MixerSource, mixer};
use rodio::{Decoder, Device, DeviceTrait, OutputStream, OutputStreamBuilder, Source, cpal};
use std::f32::consts::{FRAC_1_SQRT_2, FRAC_PI_2};
use std::fs::File;
use std::io::BufReader;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering::Relaxed};
use std::sync::{Arc, Mutex};
use std::time::Duration;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct OutputDevice {
    pub id: String,
    pub name: String,
}

pub fn output_devices() -> Result<Vec<OutputDevice>, String> {
    available_outputs().map(|outputs| outputs.into_iter().map(|(output, _)| output).collect())
}

fn available_outputs() -> Result<Vec<(OutputDevice, Device)>, String> {
    let mut devices: Vec<_> = cpal::default_host()
        .output_devices()
        .map_err(|error| format!("Could not list playback devices. {error}"))?
        .filter_map(|device| {
            let name = device.name().ok()?;
            if cfg!(target_os = "linux") && name == "default" {
                return None;
            }
            Some((name, device))
        })
        .collect();
    devices.sort_by(|left, right| left.0.cmp(&right.0));
    let mut outputs = Vec::with_capacity(devices.len());
    // CPAL exposes display names. Disambiguate equal names within the current list.
    for group in devices.chunk_by(|left, right| left.0 == right.0) {
        for (index, (name, device)) in group.iter().enumerate() {
            let output = if group.len() == 1 {
                OutputDevice {
                    id: name.clone(),
                    name: name.clone(),
                }
            } else {
                let ordinal = index + 1;
                OutputDevice {
                    id: format!("{name}\0{ordinal}"),
                    name: format!("{name} ({ordinal})"),
                }
            };
            outputs.push((output, device.clone()));
        }
    }
    Ok(outputs)
}

fn open_output(id: Option<&str>) -> Result<OutputStream, String> {
    let result = match id {
        Some(id) => {
            let (_, device) = available_outputs()?
                .into_iter()
                .find(|(output, _)| output.id == id)
                .ok_or("The selected playback device is unavailable.")?;
            OutputStreamBuilder::from_device(device)
                .and_then(|builder| builder.open_stream_or_fallback())
        }
        None => OutputStreamBuilder::open_default_stream(),
    };
    let mut stream =
        result.map_err(|error| format!("Could not open the playback device. {error}"))?;
    stream.log_on_drop(false);
    Ok(stream)
}

#[derive(Default)]
struct Master {
    // Publish direction and duration together so both decks read one coherent request.
    pause_request: AtomicU32,
    volume: AtomicU32,
}

impl Master {
    fn request_pause(&self, pause: bool, seconds: f32) {
        let millis = (seconds.clamp(0.0, 30.0) * 1000.0).round() as u32;
        self.pause_request
            .store((millis << 1) | u32::from(pause), Relaxed);
    }

    fn wants_pause(&self) -> bool {
        self.pause_request.load(Relaxed) & 1 != 0
    }
}

#[derive(Default)]
struct Controls {
    frames: AtomicU64,
    release_frames: AtomicU32,
    stopped: AtomicBool,
    finished: AtomicBool,
}

struct Deck {
    path: PathBuf,
    clip: Option<Clip>,
    duration: Option<Duration>,
    offset: Duration,
    rate: u32,
    controls: Arc<Controls>,
}

impl Deck {
    fn position(&self) -> Duration {
        let elapsed = self.controls.frames.load(Relaxed) as f64 / f64::from(self.rate);
        self.offset + Duration::from_secs_f64(elapsed)
    }

    fn finished(&self) -> bool {
        self.controls.finished.load(Relaxed)
    }
}

impl Drop for Deck {
    fn drop(&mut self) {
        self.controls.stopped.store(true, Relaxed);
    }
}

// One gain per audio frame keeps all channels in phase. The audio callback advances
// both fades independently of the window's refresh rate, including when minimized.
struct Voice<S> {
    input: S,
    master: Arc<Master>,
    controls: Arc<Controls>,
    frames: u64,
    attack_frames: u32,
    release_start: Option<(u64, f32)>,
    gain: f32,
    frame_volume: f32,
    channels_left: u16,
    pause_level: f64,
}

impl<S: Source> Voice<S> {
    fn new(input: S, master: Arc<Master>, controls: Arc<Controls>, attack_frames: u32) -> Self {
        let pause_level = if master.wants_pause() { 0.0 } else { 1.0 };
        Self {
            input,
            master,
            controls,
            frames: 0,
            attack_frames,
            release_start: None,
            gain: if attack_frames == 0 { 1.0 } else { 0.0 },
            frame_volume: 0.0,
            channels_left: 0,
            pause_level,
        }
    }

    fn advance_pause(&mut self) {
        let request = self.master.pause_request.load(Relaxed);
        let target = if request & 1 == 0 { 1.0 } else { 0.0 };
        let distance = target - self.pause_level;
        if distance == 0.0 {
            return;
        }
        // Reverse from the exact current level when focus changes mid-fade.
        let millis = request >> 1;
        let frames = (f64::from(millis) * f64::from(self.input.sample_rate()) / 1000.0).round();
        let step = 1.0 / frames.max(1.0);
        if distance.abs() <= step + 1e-9 {
            self.pause_level = target;
        } else {
            self.pause_level += step.copysign(distance);
        }
    }

    fn begin_frame(&mut self) -> Option<()> {
        if self.controls.stopped.load(Relaxed) {
            return None;
        }
        self.channels_left = self.input.channels();
        self.advance_pause();
        if self.pause_level == 0.0 {
            return Some(());
        }

        let release = self.controls.release_frames.load(Relaxed);
        if release != 0 {
            let (start, level) = *self.release_start.get_or_insert((self.frames, self.gain));
            let elapsed = self.frames - start;
            if elapsed >= u64::from(release) {
                return None;
            }
            self.gain = level * (FRAC_PI_2 * elapsed as f32 / release as f32).cos();
        } else if self.frames < u64::from(self.attack_frames) {
            self.gain = (FRAC_PI_2 * self.frames as f32 / self.attack_frames as f32).sin();
        } else {
            self.gain = 1.0;
        }

        // Reserve 3 dB for coincident peaks at the midpoint of an overlap.
        let volume = f32::from_bits(self.master.volume.load(Relaxed));
        // A cubic envelope flattens at both ends to prevent clicks on pause and resume.
        let level = self.pause_level as f32;
        let attenuation = level * level * (3.0 - 2.0 * level);
        self.frame_volume = self.gain * volume * attenuation * FRAC_1_SQRT_2;
        Some(())
    }
}

impl<S: Source> Iterator for Voice<S> {
    type Item = f32;

    fn next(&mut self) -> Option<Self::Item> {
        if self.channels_left == 0 {
            self.begin_frame()?;
        }
        self.channels_left -= 1;
        if self.pause_level == 0.0 {
            return Some(0.0);
        }
        let sample = self.input.next()?;
        if self.channels_left == 0 {
            self.frames += 1;
            self.controls.frames.store(self.frames, Relaxed);
        }
        Some(sample * self.frame_volume)
    }
}

impl<S: Source> Source for Voice<S> {
    fn current_span_len(&self) -> Option<usize> {
        self.input.current_span_len()
    }

    fn channels(&self) -> u16 {
        self.input.channels()
    }

    fn sample_rate(&self) -> u32 {
        self.input.sample_rate()
    }

    fn total_duration(&self) -> Option<Duration> {
        self.input.total_duration()
    }
}

impl<S> Drop for Voice<S> {
    fn drop(&mut self) {
        self.controls.finished.store(true, Relaxed);
    }
}

pub struct Player {
    stream: OutputStream,
    mixer: Mixer,
    mix_source: Arc<Mutex<MixerSource>>,
    mix_channels: u16,
    mix_rate: u32,
    master: Arc<Master>,
    current: Option<Deck>,
    outgoing: Option<Deck>,
}

impl Player {
    pub fn new_for_output(device: Option<&str>) -> Result<Self, String> {
        let stream = open_output(device)?;
        let mix_channels = stream.config().channel_count().max(2);
        let mix_rate = stream.config().sample_rate();
        let (mixer, source) = mixer(mix_channels, mix_rate);
        let master = Arc::new(Master::default());
        master.volume.store(1.0_f32.to_bits(), Relaxed);
        let player = Self {
            stream,
            mixer,
            mix_source: Arc::new(Mutex::new(source)),
            mix_channels,
            mix_rate,
            master,
            current: None,
            outgoing: None,
        };
        player.attach_mix();
        Ok(player)
    }

    pub fn set_output_device(&mut self, device: Option<&str>) -> Result<(), String> {
        let stream = open_output(device)?;
        // Retire the old consumer before the new stream can advance the same voices.
        drop(std::mem::replace(&mut self.stream, stream));
        self.attach_mix();
        Ok(())
    }

    fn attach_mix(&self) {
        self.stream.mixer().add(
            PlaybackSource::new(self.mix_source.clone(), self.mix_channels, self.mix_rate)
                .fade_in(Duration::from_millis(12)),
        );
    }

    fn open(path: &Path) -> Result<Decoder<BufReader<File>>, String> {
        let file =
            File::open(path).map_err(|error| format!("Could not open the track. {error}"))?;
        let decoder = Decoder::try_from(file)
            .map_err(|error| format!("Could not read this audio format. {error}"))?;
        if decoder.channels() == 0 || decoder.sample_rate() == 0 {
            return Err("The track has an invalid audio format.".into());
        }
        Ok(decoder)
    }

    pub fn play(&mut self, path: &Path, fade_secs: f32) -> Result<(), String> {
        // Validate the file before changing either deck so a bad queue entry is recoverable.
        let decoder = Self::open(path)?;
        self.play_source(path, decoder, fade_secs, None)
    }

    pub fn play_clip(&mut self, key: &Path, clip: Clip, fade_secs: f32) -> Result<(), String> {
        let decoder = clip.decoder()?;
        self.play_source(key, decoder, fade_secs, Some(clip))
    }

    fn play_source(
        &mut self,
        key: &Path,
        source: impl Source + Send + 'static,
        fade_secs: f32,
        clip: Option<Clip>,
    ) -> Result<(), String> {
        if source.channels() == 0 || source.sample_rate() == 0 {
            return Err("The track has an invalid audio format.".into());
        }
        let mut fade = fade_secs.clamp(0.0, 30.0);
        if let Some(total) = source.total_duration() {
            fade = fade.min(total.as_secs_f32() * 0.5);
        }
        if let Some(deck) = self.current.as_ref().filter(|deck| !deck.finished()) {
            if let Some(total) = deck.duration {
                fade = fade.min(total.saturating_sub(deck.position()).as_secs_f32());
            }
        } else {
            fade = 0.0;
        }
        if self.master.wants_pause() {
            fade = 0.0;
        }

        self.outgoing = self.current.take().filter(|_| fade > 0.0);
        if let Some(deck) = &self.outgoing {
            let frames = (fade * deck.rate as f32).round() as u32;
            deck.controls.release_frames.store(frames.max(1), Relaxed);
        }
        self.set_paused(false);
        let attack = if fade_secs > 0. && self.outgoing.is_none() {
            fade_secs.min(0.25)
        } else {
            fade
        };
        self.start(key.to_owned(), source, Duration::ZERO, attack, clip);
        Ok(())
    }

    fn start(
        &mut self,
        path: PathBuf,
        source: impl Source + Send + 'static,
        offset: Duration,
        fade: f32,
        clip: Option<Clip>,
    ) {
        let controls = Arc::new(Controls::default());
        let rate = source.sample_rate();
        self.current = Some(Deck {
            path,
            clip,
            duration: source.total_duration(),
            rate,
            controls: controls.clone(),
            offset,
        });
        let attack_frames = (fade * rate as f32).round() as u32;
        self.mixer.add(Voice::new(
            source,
            self.master.clone(),
            controls,
            attack_frames,
        ));
    }

    pub fn seek(&mut self, to: Duration) -> Result<(), String> {
        let deck = self.current.as_ref().ok_or("Choose a track first.")?;
        let path = deck.path.clone();
        let to = deck.duration.map_or(to, |total| total.min(to));
        // Seek off the audio callback. A failed seek leaves the original decoder playing.
        if let Some(clip) = deck.clip.clone() {
            let mut decoder = clip.decoder()?;
            decoder
                .try_seek(to)
                .map_err(|error| format!("Could not seek in this track. {error}"))?;
            self.outgoing = None;
            self.start(path, decoder, to, 0.0, Some(clip));
        } else {
            let mut decoder = Self::open(&path)?;
            decoder
                .try_seek(to)
                .map_err(|error| format!("Could not seek in this track. {error}"))?;
            self.outgoing = None;
            self.start(path, decoder, to, 0.0, None);
        }
        Ok(())
    }

    pub fn seekable(&self) -> bool {
        self.current.is_some()
    }

    pub fn set_paused(&self, paused: bool) {
        self.fade_pause(paused, 0.0);
    }

    pub fn fade_pause(&self, pause: bool, seconds: f32) {
        self.master.request_pause(pause, seconds);
    }

    pub fn set_volume(&mut self, volume: f32) {
        self.master
            .volume
            .store(volume.clamp(0.0, 1.0).to_bits(), Relaxed);
    }

    pub fn stop(&mut self) {
        self.current = None;
        self.outgoing = None;
    }

    pub fn retain_outgoing(&mut self, allowed: impl Fn(&Path) -> bool) {
        if self
            .outgoing
            .as_ref()
            .is_some_and(|deck| !allowed(&deck.path))
        {
            self.outgoing = None;
        }
    }

    pub fn cut(&mut self, path: &Path) {
        if self.current_path() == Some(path) {
            self.stop();
        } else if self.outgoing.as_ref().is_some_and(|deck| deck.path == path) {
            self.outgoing = None;
        }
    }

    pub fn current_path(&self) -> Option<&Path> {
        self.current.as_ref().map(|deck| deck.path.as_path())
    }

    pub fn position(&self) -> Duration {
        self.current.as_ref().map_or(Duration::ZERO, Deck::position)
    }

    pub fn duration(&self) -> Option<Duration> {
        self.current.as_ref().and_then(|deck| deck.duration)
    }

    pub fn ended(&self) -> bool {
        self.current.as_ref().is_some_and(Deck::finished)
    }
}

// Keep decoders and their fade clocks alive while the operating system stream is replaced.
struct PlaybackSource {
    mixer: Arc<Mutex<MixerSource>>,
    channels: u16,
    rate: u32,
    samples: Vec<f32>,
    index: usize,
}

impl PlaybackSource {
    fn new(mixer: Arc<Mutex<MixerSource>>, channels: u16, rate: u32) -> Self {
        let block_samples = 64 * usize::from(channels);
        Self {
            mixer,
            channels,
            rate,
            samples: vec![0.0; block_samples],
            index: block_samples,
        }
    }
}

impl Iterator for PlaybackSource {
    type Item = f32;

    fn next(&mut self) -> Option<f32> {
        if self.index == self.samples.len() {
            let mut mixer = self.mixer.lock().ok()?;
            for sample in &mut self.samples {
                *sample = mixer.next().unwrap_or(0.0);
            }
            self.index = 0;
        }
        let sample = self.samples[self.index];
        self.index += 1;
        Some(sample)
    }
}

impl Source for PlaybackSource {
    fn current_span_len(&self) -> Option<usize> {
        None
    }

    fn channels(&self) -> u16 {
        self.channels
    }

    fn sample_rate(&self) -> u32 {
        self.rate
    }

    fn total_duration(&self) -> Option<Duration> {
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use rodio::buffer::SamplesBuffer;

    fn test_voice(attack: u32) -> Voice<SamplesBuffer> {
        let master = Arc::new(Master::default());
        master.volume.store(1.0_f32.to_bits(), Relaxed);
        Voice::new(
            SamplesBuffer::new(2, 48_000, vec![1.0; 2048]),
            master,
            Arc::new(Controls::default()),
            attack,
        )
    }

    #[test]
    fn replacing_output_preserves_the_active_voice_position() {
        let (input, output) = mixer(2, 48_000);
        let output = Arc::new(Mutex::new(output));
        let voice = test_voice(0);
        let controls = voice.controls.clone();
        let mut first = PlaybackSource::new(output.clone(), 2, 48_000);
        assert_eq!(first.by_ref().take(128).sum::<f32>(), 0.0);
        input.add(voice);
        assert_eq!(first.by_ref().take(128).count(), 128);
        assert_eq!(controls.frames.load(Relaxed), 64);
        drop(first);

        let mut second = PlaybackSource::new(output, 2, 48_000);
        assert_eq!(second.next(), Some(FRAC_1_SQRT_2));
        assert_eq!(controls.frames.load(Relaxed), 128);
        assert!(!controls.finished.load(Relaxed));
    }

    #[test]
    fn overlap_preserves_power_and_stereo_balance_then_retires_the_old_voice() {
        let mut old = test_voice(0);
        let mut new = test_voice(480);
        old.controls.release_frames.store(480, Relaxed);
        for _ in 0..480 {
            let a = old.next().unwrap();
            let b = new.next().unwrap();
            assert_eq!(old.next(), Some(a));
            assert_eq!(new.next(), Some(b));
            assert!((a * a + b * b - 0.5).abs() < 1.0e-6);
            assert!(a + b <= 1.000001);
        }
        assert_eq!(old.next(), None);
        assert_eq!(new.next(), Some(FRAC_1_SQRT_2));
    }

    #[test]
    fn pause_freezes_fades_and_cut_works_during_pause() {
        let mut voice = test_voice(100);
        for _ in 0..100 {
            voice.next();
        }
        voice.master.request_pause(true, 0.0);
        assert!(voice.by_ref().take(200).all(|sample| sample == 0.0));
        assert_eq!(voice.controls.frames.load(Relaxed), 50);
        voice.master.request_pause(false, 0.0);
        assert!((voice.next().unwrap() - 0.5).abs() < 1.0e-6);
        voice.next();
        voice.master.request_pause(true, 0.0);
        voice.controls.stopped.store(true, Relaxed);
        assert_eq!(voice.next(), None);
    }

    #[test]
    fn focus_fade_reverses_and_freezes_both_decks_when_silent() {
        let mut old = test_voice(0);
        let mut new = test_voice(1024);
        old.controls.release_frames.store(1024, Relaxed);
        new.master = old.master.clone();
        let master = old.master.clone();
        let power = |a: &mut Voice<SamplesBuffer>, b: &mut Voice<SamplesBuffer>| {
            let x = a.next().unwrap();
            let y = b.next().unwrap();
            assert_eq!(a.next(), Some(x));
            assert_eq!(b.next(), Some(y));
            x * x + y * y
        };
        master.request_pause(true, 0.01);
        let mut before = 0.5;
        for _ in 0..240 {
            let now = power(&mut old, &mut new);
            assert!(now <= before);
            before = now;
        }
        assert!((before - 0.125).abs() < 1e-5);
        master.request_pause(false, 0.01);
        let reversed = power(&mut old, &mut new);
        assert!(reversed > before && reversed - before < 0.005);
        master.request_pause(true, 0.01);
        for _ in 0..241 {
            power(&mut old, &mut new);
        }
        let paused_at = old.frames;
        for _ in 0..100 {
            assert_eq!(power(&mut old, &mut new), 0.0);
        }
        assert_eq!((old.frames, new.frames), (paused_at, paused_at));
        master.request_pause(false, 0.01);
        for _ in 0..480 {
            let now = power(&mut old, &mut new);
            assert!(now <= 0.500001);
        }
        assert_eq!(new.pause_level, 1.0);
        assert_eq!(new.frames, paused_at + 480);
    }

    #[test]
    fn resampled_track_signals_natural_end_and_releases_decoder() {
        let voice = test_voice(0);
        let controls = voice.controls.clone();
        let (mixer, mut output) = rodio::mixer::mixer(2, 44_100);
        mixer.add(voice);
        assert!(!controls.finished.load(Relaxed));
        let samples = output.by_ref().take(4096).count();
        assert!((1870..1900).contains(&samples));
        assert_eq!(controls.frames.load(Relaxed), 1024);
        assert!(controls.finished.load(Relaxed));
    }
}
