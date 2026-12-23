//! Bardwidth v0.24.0 | Clear song fades, softer moments and stable playback volume.

use crate::youtube::Clip;
use rodio::cpal::traits::HostTrait;
use rodio::mixer::{Mixer, MixerSource, mixer};
use rodio::{Decoder, Device, DeviceTrait, OutputStream, OutputStreamBuilder, Source, cpal};
use serde::{Deserialize, Serialize};
use std::f32::consts::FRAC_1_SQRT_2;
use std::fs::File;
use std::io::BufReader;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering::Relaxed};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct OutputDevice {
    pub id: String,
    pub name: String,
}

/// RMS and sample peak measured off the playback callback over a bounded decoded pass.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct AudioLevel {
    pub rms: f32,
    pub peak: f32,
    pub complete: bool,
    pub frames: u64,
}

impl AudioLevel {
    pub fn gain(self) -> f32 {
        const TARGET_RMS: f32 = 0.125_892_54;
        const PEAK_CEILING: f32 = 0.95;
        if self.frames < 1024
            || !self.rms.is_finite()
            || !self.peak.is_finite()
            || self.rms < 0.0
            || self.peak <= 0.0
            || self.rms > self.peak
        {
            return 1.0;
        }
        let requested = if self.rms >= 0.000_01 {
            TARGET_RMS / self.rms
        } else {
            1.0
        };
        // Unseen audio may have higher peaks. Partial analysis can only reduce gain.
        let maximum = if self.complete { 1.995_262_3 } else { 1.0 };
        requested
            .min(maximum)
            .min(PEAK_CEILING / self.peak)
            .max(0.0)
    }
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
    #[cfg(windows)]
    let native = crate::system_context::windows::output_endpoints().unwrap_or_default();
    // Only unique name matches can safely bridge CPAL to native endpoint identities.
    for group in devices.chunk_by(|left, right| left.0 == right.0) {
        for (index, (name, device)) in group.iter().enumerate() {
            let mut output = if group.len() == 1 {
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
            #[cfg(windows)]
            if group.len() == 1 {
                let mut matching = native.iter().filter(|(_, candidate)| candidate == name);
                if let Some((id, _)) = matching.next()
                    && matching.next().is_none()
                {
                    output.id = format!("wasapi:{id}");
                }
            }
            #[cfg(not(windows))]
            let _ = &mut output;
            outputs.push((output, device.clone()));
        }
    }
    Ok(outputs)
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum OutputHealth {
    Ready,
    Failed { message: String },
}

#[derive(Default)]
struct StreamFault {
    failed: AtomicBool,
    message: Mutex<Option<String>>,
}

struct OpenedOutput {
    stream: OutputStream,
    device: Device,
    identity: OutputDevice,
    fault: Arc<StreamFault>,
    default_id: Option<String>,
}

fn matches_output_id(output: &OutputDevice, id: &str) -> bool {
    output.id == id
        || output.name == id
        || id
            .split_once('\0')
            .is_some_and(|(name, ordinal)| output.name == format!("{name} ({ordinal})"))
}

fn default_output_id() -> Option<String> {
    #[cfg(windows)]
    if let Some(id) = crate::system_context::windows::default_output_id() {
        return Some(format!("wasapi:{id}"));
    }
    #[cfg(target_os = "linux")]
    if let Some(id) = crate::system_context::default_output_id() {
        return Some(id);
    }
    cpal::default_host()
        .default_output_device()
        .and_then(|device| device.name().ok())
}

fn open_device(device: Device, identity: OutputDevice) -> Result<OpenedOutput, String> {
    let fault = Arc::new(StreamFault::default());
    let callback_fault = fault.clone();
    let mut stream = OutputStreamBuilder::from_device(device.clone())
        .map(|builder| {
            builder.with_error_callback(move |error| {
                callback_fault.failed.store(true, Relaxed);
                if let Ok(mut message) = callback_fault.message.try_lock() {
                    *message = Some(format!("The playback device stopped responding. {error}"));
                }
            })
        })
        .and_then(|builder| builder.open_stream_or_fallback())
        .map_err(|error| format!("Could not open the playback device. {error}"))?;
    stream.log_on_drop(false);
    Ok(OpenedOutput {
        stream,
        device,
        identity,
        fault,
        default_id: default_output_id(),
    })
}

fn open_output(id: Option<&str>) -> Result<OpenedOutput, String> {
    let (identity, device) = match id {
        Some(id) => available_outputs()?
            .into_iter()
            .find(|(output, _)| matches_output_id(output, id))
            .ok_or("The selected playback device is unavailable.")?,
        None => {
            let device = cpal::default_host()
                .default_output_device()
                .ok_or("The system default playback device is unavailable.")?;
            let name = device
                .name()
                .map_err(|error| format!("Could not identify the playback device. {error}"))?;
            let identity = available_outputs()
                .ok()
                .and_then(|outputs| {
                    let default = default_output_id();
                    let mut matching = outputs.into_iter().filter(|(output, _)| {
                        default.as_ref().is_some_and(|id| output.id == *id) || output.name == name
                    });
                    let first = matching.next()?;
                    matching.next().is_none().then_some(first.0)
                })
                .unwrap_or_else(|| OutputDevice {
                    id: default_output_id().unwrap_or_else(|| name.clone()),
                    name,
                });
            (identity, device)
        }
    };
    open_device(device, identity)
}

struct Master {
    // Publish direction and duration together so both decks read one coherent request.
    pause_request: AtomicU32,
    user_pause_request: AtomicU32,
    interruption_pause_request: AtomicU32,
    route_paused: AtomicBool,
    volume: AtomicU32,
    duck_request: AtomicU64,
    consistent_volume: AtomicBool,
}

impl Default for Master {
    fn default() -> Self {
        Self {
            pause_request: AtomicU32::new(0),
            user_pause_request: AtomicU32::new(0),
            interruption_pause_request: AtomicU32::new(0),
            route_paused: AtomicBool::new(false),
            volume: AtomicU32::new(1.0_f32.to_bits()),
            duck_request: AtomicU64::new(u64::from(1.0_f32.to_bits())),
            consistent_volume: AtomicBool::new(false),
        }
    }
}

impl Master {
    fn request_pause(&self, pause: bool, seconds: f32) {
        let millis = (seconds.clamp(0.0, 30.0) * 1000.0).round() as u32;
        self.user_pause_request
            .store((millis << 1) | u32::from(pause), Relaxed);
        self.publish_pause(millis);
    }

    fn request_interruption_pause(&self, pause: bool, seconds: f32) {
        let millis = (seconds.clamp(0.0, 30.0) * 1000.0).round() as u32;
        self.interruption_pause_request
            .store((millis << 1) | u32::from(pause), Relaxed);
        self.publish_pause(millis);
    }

    fn request_route_pause(&self, pause: bool) {
        self.route_paused.store(pause, Relaxed);
        self.publish_pause(if pause { 0 } else { 150 });
    }

    fn publish_pause(&self, millis: u32) {
        let route_paused = self.route_paused.load(Relaxed);
        let paused = route_paused
            || self.user_pause_request.load(Relaxed) & 1 != 0
            || self.interruption_pause_request.load(Relaxed) & 1 != 0;
        let millis = if route_paused { 0 } else { millis };
        self.pause_request
            .store((millis << 1) | u32::from(paused), Relaxed);
    }

    fn request_duck(&self, gain: f32, seconds: f32) {
        let gain = if gain.is_finite() {
            gain.clamp(0.0, 1.0)
        } else {
            1.0
        };
        let millis = (seconds.clamp(0.0, 30.0) * 1000.0).round() as u64;
        self.duck_request
            .store((millis << 32) | u64::from(gain.to_bits()), Relaxed);
    }

    fn wants_pause(&self) -> bool {
        self.pause_request.load(Relaxed) & 1 != 0
    }
}

/// How a song enters.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Entry {
    pub fade: f32,
    /// Position in the new song in seconds.
    pub start: f32,
}

impl From<f32> for Entry {
    fn from(fade: f32) -> Self {
        Self { fade, start: 0.0 }
    }
}

#[derive(Default)]
struct Controls {
    frames: AtomicU64,
    release_frames: AtomicU32,
    stopped: AtomicBool,
    finished: AtomicBool,
    /// How soft this song plays while a game is quiet, and how fast it gets there. A song that
    /// fades out keeps its own value.
    soften_request: AtomicU64,
}

impl Controls {
    fn request_soften(&self, amount: f32, seconds: f32) {
        let amount = if amount.is_finite() {
            amount.clamp(0.0, 1.0)
        } else {
            0.0
        };
        let millis = (seconds.clamp(0.0, 30.0) * 1000.0).round() as u64;
        self.soften_request
            .store((millis << 32) | u64::from(amount.to_bits()), Relaxed);
    }
}

struct Deck {
    path: PathBuf,
    clip: Option<Clip>,
    duration: Option<Duration>,
    offset: Duration,
    rate: u32,
    controls: Arc<Controls>,
    level: Option<AudioLevel>,
    /// Time this song was already heard before the listener moved inside it.
    heard: Duration,
}

impl Deck {
    fn played(&self) -> Duration {
        let frames = self.controls.frames.load(Relaxed) as f64;
        Duration::from_secs_f64(frames / f64::from(self.rate))
    }

    fn position(&self) -> Duration {
        self.offset + self.played()
    }

    fn listened(&self) -> Duration {
        self.heard + self.played()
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
    duck_level: f32,
    soften_level: f32,
    /// One gentle low-pass per channel. It only shapes the sound while the song is softened.
    lows: [f32; SOFT_CHANNELS],
    tone: f32,
    track_gain: f32,
    normalization_level: f32,
}

const SOFT_CHANNELS: usize = 8;
/// A strong song in a quiet moment loses about 3.5 dB and some of its brightness.
const SOFT_GAIN: f32 = 0.33;
const SOFT_TONE: f32 = 0.55;
const SOFT_CUTOFF: f32 = 2_200.0;

fn transition_envelope(progress: f32) -> f32 {
    let progress = progress.clamp(0.0, 1.0);
    progress * progress * (3.0 - 2.0 * progress)
}

impl<S: Source> Voice<S> {
    fn new(input: S, master: Arc<Master>, controls: Arc<Controls>, attack_frames: u32) -> Self {
        let pause_level = if master.wants_pause() { 0.0 } else { 1.0 };
        let duck_level = f32::from_bits(master.duck_request.load(Relaxed) as u32);
        let soften_level = f32::from_bits(controls.soften_request.load(Relaxed) as u32);
        let tone = 1.0 - (-std::f32::consts::TAU * SOFT_CUTOFF / input.sample_rate() as f32).exp();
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
            duck_level,
            soften_level,
            lows: [0.0; SOFT_CHANNELS],
            tone,
            track_gain: 1.0,
            normalization_level: 1.0,
        }
    }

    fn with_level(mut self, level: Option<AudioLevel>) -> Self {
        self.track_gain = level.map_or(1.0, AudioLevel::gain);
        if self.master.consistent_volume.load(Relaxed) {
            self.normalization_level = self.track_gain;
        }
        self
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
        let request = self.master.duck_request.load(Relaxed);
        let target = f32::from_bits(request as u32);
        let frames = ((request >> 32) as f32 * self.input.sample_rate() as f32 / 1000.0).max(1.0);
        let distance = target - self.duck_level;
        self.duck_level += distance.clamp(-1.0 / frames, 1.0 / frames);
        let request = self.controls.soften_request.load(Relaxed);
        let target = f32::from_bits(request as u32);
        let frames = ((request >> 32) as f32 * self.input.sample_rate() as f32 / 1000.0).max(1.0);
        self.soften_level += (target - self.soften_level).clamp(-1.0 / frames, 1.0 / frames);
        let normalization = if self.master.consistent_volume.load(Relaxed) {
            self.track_gain
        } else {
            1.0
        };
        let normalization_step = 1.0 / (self.input.sample_rate() as f32 * 0.25).max(1.0);
        self.normalization_level += (normalization - self.normalization_level)
            .clamp(-normalization_step, normalization_step);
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
            self.gain = level * (1.0 - transition_envelope(elapsed as f32 / release as f32));
        } else if self.frames < u64::from(self.attack_frames) {
            self.gain = transition_envelope(self.frames as f32 / self.attack_frames as f32);
        } else {
            self.gain = 1.0;
        }

        // Retain the existing output headroom. Equal-gain fades make the handoff
        // audible without boosting the user volume or adding an abrupt gap.
        let volume = f32::from_bits(self.master.volume.load(Relaxed));
        // A cubic envelope flattens at both ends to prevent clicks on pause and resume.
        let level = self.pause_level as f32;
        let attenuation = level * level * (3.0 - 2.0 * level);
        self.frame_volume = self.gain
            * volume
            * attenuation
            * self.duck_level
            * (1.0 - SOFT_GAIN * transition_envelope(self.soften_level))
            * self.normalization_level
            * FRAC_1_SQRT_2;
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
        let low = &mut self.lows[usize::from(self.channels_left) % SOFT_CHANNELS];
        let sample = if self.soften_level > 0.0 {
            *low += self.tone * (sample - *low);
            sample + (*low - sample) * SOFT_TONE * self.soften_level
        } else {
            *low = sample;
            sample
        };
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
    output_device: Device,
    output_identity: OutputDevice,
    output_fault: Arc<StreamFault>,
    follows_default: bool,
    observed_default: Option<String>,
    output_health: OutputHealth,
    last_output_check: Option<Instant>,
    mixer: Mixer,
    mix_source: Arc<Mutex<MixerSource>>,
    mix_channels: u16,
    mix_rate: u32,
    master: Arc<Master>,
    current: Option<Deck>,
    outgoing: Option<Deck>,
    next_level: Option<AudioLevel>,
}

impl Player {
    pub fn new_for_output(device: Option<&str>) -> Result<Self, String> {
        let opened = open_output(device)?;
        let follows_default = device.is_none() || is_default_proxy(&opened.identity.name);
        let mix_channels = opened.stream.config().channel_count().max(2);
        let mix_rate = opened.stream.config().sample_rate();
        let (mixer, source) = mixer(mix_channels, mix_rate);
        let master = Arc::new(Master::default());
        master.volume.store(1.0_f32.to_bits(), Relaxed);
        let player = Self {
            stream: opened.stream,
            output_device: opened.device,
            output_identity: opened.identity,
            output_fault: opened.fault,
            follows_default,
            observed_default: opened.default_id,
            output_health: OutputHealth::Ready,
            last_output_check: None,
            mixer,
            mix_source: Arc::new(Mutex::new(source)),
            mix_channels,
            mix_rate,
            master,
            current: None,
            outgoing: None,
            next_level: None,
        };
        player.attach_mix();
        Ok(player)
    }

    pub fn set_output_device(&mut self, device: Option<&str>) -> Result<(), String> {
        let opened = open_output(device)?;
        self.follows_default = device.is_none() || is_default_proxy(&opened.identity.name);
        self.replace_output(opened);
        Ok(())
    }

    fn replace_output(&mut self, opened: OpenedOutput) {
        // Only the engine may reopen the interruption gate after applying recovery policy.
        self.master.request_interruption_pause(true, 0.0);
        // Retire the old consumer before the new stream can advance the same voices.
        drop(std::mem::replace(&mut self.stream, opened.stream));
        self.output_device = opened.device;
        self.output_identity = opened.identity;
        self.output_fault = opened.fault;
        self.observed_default = opened.default_id;
        self.output_health = OutputHealth::Ready;
        self.last_output_check = None;
        self.attach_mix();
        self.master.request_route_pause(false);
    }

    pub fn output_identity(&self) -> &OutputDevice {
        &self.output_identity
    }

    pub fn output_health(&self) -> OutputHealth {
        if self.output_fault.failed.load(Relaxed) {
            self.master.request_route_pause(true);
            let message = self
                .output_fault
                .message
                .try_lock()
                .ok()
                .and_then(|message| message.clone())
                .unwrap_or_else(|| "The playback device stopped responding.".into());
            OutputHealth::Failed { message }
        } else {
            self.output_health.clone()
        }
    }

    pub fn check_output(&mut self) -> OutputHealth {
        let stream_health = self.output_health();
        if stream_health != OutputHealth::Ready {
            return stream_health;
        }
        if self
            .last_output_check
            .is_some_and(|last| last.elapsed() < Duration::from_secs(1))
        {
            return OutputHealth::Ready;
        }
        self.last_output_check = Some(Instant::now());
        let present = self.output_present();
        let current_default = default_output_id();
        if is_default_proxy(&self.output_identity.name)
            && self
                .observed_default
                .as_ref()
                .is_none_or(|id| !id.starts_with("pulse:"))
            && current_default
                .as_ref()
                .is_some_and(|id| id.starts_with("pulse:"))
        {
            // The asynchronous server observer has identified the initially opened route.
            self.observed_default = current_default.clone();
        }
        let default_changed = self.follows_default
            && self.observed_default.is_some()
            && current_default != self.observed_default;
        let message = match (present, default_changed) {
            (Ok(false), _) => Some(format!(
                "{} is disconnected. Playback is paused until that device returns or you choose another output.",
                self.output_identity.name
            )),
            (_, true) => Some(
                "The system playback output changed. Playback is paused before changing routes."
                    .into(),
            ),
            (Err(error), _) => Some(error),
            _ => None,
        };
        if let Some(message) = message {
            self.master.request_route_pause(true);
            self.output_health = OutputHealth::Failed { message };
        }
        self.output_health.clone()
    }

    fn output_present(&self) -> Result<bool, String> {
        #[cfg(windows)]
        if let Some(id) = self.output_identity.id.strip_prefix("wasapi:") {
            return crate::system_context::windows::output_endpoints()
                .map(|outputs| outputs.iter().any(|(candidate, _)| candidate == id));
        }
        if is_default_proxy(&self.output_identity.name) {
            return Ok(cpal::default_host().default_output_device().is_some());
        }
        available_outputs().map(|outputs| {
            outputs
                .iter()
                .any(|(output, _)| output.id == self.output_identity.id)
        })
    }

    pub fn reconnect_output(&mut self, allow_default_fallback: bool) -> Result<(), String> {
        self.master.request_route_pause(true);
        if !allow_default_fallback
            && is_default_proxy(&self.output_identity.name)
            && self
                .observed_default
                .as_ref()
                .is_some_and(|id| id.starts_with("pulse:"))
            && default_output_id() != self.observed_default
        {
            return Err("The original system output has changed. Choose an output or enable fallback before resuming.".into());
        }
        let opened = if allow_default_fallback && self.follows_default {
            open_output(None)
        } else {
            self.output_present()
                .and_then(|present| {
                    if !present {
                        return Err("The selected playback device has not returned.".into());
                    }
                    open_device(self.output_device.clone(), self.output_identity.clone())
                })
                .or_else(|error| {
                    if allow_default_fallback {
                        open_output(None)
                    } else {
                        Err(error)
                    }
                })
        };
        let opened = match opened {
            Ok(opened) => opened,
            Err(message) => {
                self.output_health = OutputHealth::Failed {
                    message: message.clone(),
                };
                return Err(message);
            }
        };
        self.replace_output(opened);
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

    pub fn play(&mut self, path: &Path, entry: impl Into<Entry>) -> Result<(), String> {
        // Validate the file before changing either deck so a bad queue entry is recoverable.
        let mut entry = entry.into();
        let mut decoder = Self::open(path)?;
        if !Self::skip_to(&mut decoder, entry.start) {
            entry.start = 0.0;
            decoder = Self::open(path)?;
        }
        self.play_source(path, decoder, entry, None)
    }

    pub fn play_clip(
        &mut self,
        key: &Path,
        clip: Clip,
        entry: impl Into<Entry>,
    ) -> Result<(), String> {
        let mut entry = entry.into();
        let mut decoder = clip.decoder()?;
        if !Self::skip_to(&mut decoder, entry.start) {
            entry.start = 0.0;
            decoder = clip.decoder()?;
        }
        self.play_source(key, decoder, entry, Some(clip))
    }

    /// A song that cannot be entered in the middle plays from its beginning.
    fn skip_to(decoder: &mut impl Source, start: f32) -> bool {
        !start.is_finite()
            || start <= 0.0
            || decoder.try_seek(Duration::from_secs_f32(start)).is_ok()
    }

    fn play_source(
        &mut self,
        key: &Path,
        source: impl Source + Send + 'static,
        entry: Entry,
        clip: Option<Clip>,
    ) -> Result<(), String> {
        if source.channels() == 0 || source.sample_rate() == 0 {
            return Err("The track has an invalid audio format.".into());
        }
        let fade_secs = entry.fade;
        let start = if entry.start.is_finite() {
            entry.start.max(0.0)
        } else {
            0.0
        };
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
        let level = self.next_level.take();
        let offset = Duration::from_secs_f32(start);
        self.start(key.to_owned(), source, offset, attack, clip, level);
        Ok(())
    }

    fn start(
        &mut self,
        path: PathBuf,
        source: impl Source + Send + 'static,
        offset: Duration,
        fade: f32,
        clip: Option<Clip>,
        level: Option<AudioLevel>,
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
            level,
            heard: Duration::ZERO,
        });
        let attack_frames = (fade * rate as f32).round() as u32;
        self.mixer.add(
            Voice::new(source, self.master.clone(), controls, attack_frames).with_level(level),
        );
    }

    pub fn seek(&mut self, to: Duration) -> Result<(), String> {
        let deck = self.current.as_ref().ok_or("Choose a track first.")?;
        let path = deck.path.clone();
        let level = deck.level;
        let heard = deck.listened();
        let softness = deck.controls.soften_request.load(Relaxed);
        let to = deck.duration.map_or(to, |total| total.min(to));
        // Seek off the audio callback. A failed seek leaves the original decoder playing.
        if let Some(clip) = deck.clip.clone() {
            let mut decoder = clip.decoder()?;
            decoder
                .try_seek(to)
                .map_err(|error| format!("Could not seek in this track. {error}"))?;
            self.outgoing = None;
            self.start(path, decoder, to, 0.0, Some(clip), level);
        } else {
            let mut decoder = Self::open(&path)?;
            decoder
                .try_seek(to)
                .map_err(|error| format!("Could not seek in this track. {error}"))?;
            self.outgoing = None;
            self.start(path, decoder, to, 0.0, None, level);
        }
        if let Some(deck) = &mut self.current {
            // Moving forward does not count as having listened to the part in between.
            deck.heard = heard;
            deck.controls.soften_request.store(softness, Relaxed);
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

    pub fn set_interruption_paused(&self, paused: bool, seconds: f32) {
        self.master.request_interruption_pause(paused, seconds);
    }

    pub fn set_duck_gain(&self, gain: f32, seconds: f32) {
        self.master.request_duck(gain, seconds);
    }

    /// Let the playing song step back, from 0 for its full sound to 1 for a quiet moment.
    pub fn soften(&self, amount: f32, seconds: f32) {
        if let Some(deck) = &self.current {
            deck.controls.request_soften(amount, seconds);
        }
    }

    pub fn set_track_level(&mut self, level: Option<AudioLevel>) {
        self.next_level = level;
    }

    pub fn set_consistent_volume(&self, enabled: bool) {
        self.master.consistent_volume.store(enabled, Relaxed);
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

    /// How long the current song was really heard. Seeking does not add to it.
    pub fn listened(&self) -> Duration {
        self.current.as_ref().map_or(Duration::ZERO, Deck::listened)
    }

    pub fn duration(&self) -> Option<Duration> {
        self.current.as_ref().and_then(|deck| deck.duration)
    }

    pub fn ended(&self) -> bool {
        self.current.as_ref().is_some_and(Deck::finished)
    }
}

fn is_default_proxy(name: &str) -> bool {
    cfg!(target_os = "linux") && matches!(name, "default" | "pulse" | "pipewire")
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
            drop(mixer);
            crate::spectrum::push(&self.samples, self.channels, self.rate);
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

    fn measured(rms: f32, peak: f32, complete: bool) -> AudioLevel {
        AudioLevel {
            rms,
            peak,
            complete,
            frames: 48_000,
        }
    }

    #[test]
    fn measured_gain_matches_levels_without_amplifying_unseen_audio() {
        let quiet = measured(0.08, 0.4, true);
        let loud = measured(0.32, 0.9, true);
        assert!((quiet.rms * quiet.gain() - loud.rms * loud.gain()).abs() < 0.000_001);
        assert_eq!(measured(0.02, 0.1, false).gain(), 1.0);
        assert!(measured(0.3, 0.8, false).gain() < 1.0);
        assert!(measured(0.01, 0.8, true).gain() * 0.8 <= 0.95 + f32::EPSILON);
        assert!(measured(0.001, 0.01, true).gain() < 2.0);
        assert_eq!(measured(0.000_001, 0.01, true).gain(), 1.0);
    }

    #[test]
    fn invalid_or_short_analysis_never_changes_the_gain() {
        for level in [
            AudioLevel::default(),
            AudioLevel {
                frames: 10,
                ..measured(0.1, 0.4, true)
            },
            measured(f32::NAN, 0.4, true),
            measured(0.1, f32::INFINITY, true),
            measured(-0.1, 0.4, true),
            measured(0.5, 0.4, true),
        ] {
            assert_eq!(level.gain(), 1.0);
        }
    }

    #[test]
    fn normalization_toggle_smooths_gain_and_preserves_volume_and_pause() {
        let master = Arc::new(Master::default());
        let controls = Arc::new(Controls::default());
        let level = measured(0.5, 0.5, true);
        let mut voice = Voice::new(
            SamplesBuffer::new(1, 1000, vec![0.5; 2000]),
            master.clone(),
            controls.clone(),
            0,
        )
        .with_level(Some(level));
        master.volume.store(0.6_f32.to_bits(), Relaxed);
        let before = voice.next().unwrap();
        assert!((before - 0.5 * 0.6 * FRAC_1_SQRT_2).abs() < 0.000_001);
        master.consistent_volume.store(true, Relaxed);
        let first = voice.next().unwrap();
        assert!((first - before).abs() < 0.002);
        for _ in 0..250 {
            voice.next();
        }
        let after = voice.next().unwrap();
        assert!((after - before * level.gain()).abs() < 0.000_001);
        assert_eq!(master.volume.load(Relaxed), 0.6_f32.to_bits());
        master.request_pause(true, 0.0);
        let position = controls.frames.load(Relaxed);
        master.consistent_volume.store(false, Relaxed);
        for _ in 0..300 {
            assert_eq!(voice.next(), Some(0.0));
        }
        assert_eq!(controls.frames.load(Relaxed), position);
        assert!(master.wants_pause());
        master.request_pause(false, 0.0);
        assert!((voice.next().unwrap() - before).abs() < 0.000_001);
    }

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
    fn track_start_cannot_bypass_interruption_or_route_pause() {
        let mut voice = test_voice(0);
        let master = voice.master.clone();
        master.request_interruption_pause(true, 0.0);
        // This is the unpause request issued by play_source after it validates a new track.
        master.request_pause(false, 0.0);
        assert!(voice.by_ref().take(64).all(|sample| sample == 0.0));
        assert_eq!(voice.controls.frames.load(Relaxed), 0);
        master.request_route_pause(true);
        master.request_interruption_pause(false, 0.0);
        master.request_pause(false, 0.0);
        assert!(voice.by_ref().take(64).all(|sample| sample == 0.0));
        assert_eq!(voice.controls.frames.load(Relaxed), 0);
        master.request_interruption_pause(true, 0.0);
        master.request_route_pause(false);
        assert!(voice.by_ref().take(64).all(|sample| sample == 0.0));
        assert_eq!(voice.controls.frames.load(Relaxed), 0);
        master.request_interruption_pause(false, 0.0);
        assert!(voice.next().unwrap() > 0.0);
    }

    #[test]
    fn later_soft_policy_updates_cannot_turn_route_loss_into_a_fade() {
        let mut voice = test_voice(0);
        assert!(voice.by_ref().take(64).all(|sample| sample > 0.0));
        let stopped_at = voice.controls.frames.load(Relaxed);
        voice.master.request_route_pause(true);
        voice.master.request_interruption_pause(true, 0.75);
        voice.master.request_pause(false, 0.75);
        assert!(voice.by_ref().take(64).all(|sample| sample == 0.0));
        assert_eq!(voice.controls.frames.load(Relaxed), stopped_at);
    }

    #[test]
    fn ducking_preserves_user_volume_and_does_not_release_user_pause() {
        let master = Arc::new(Master::default());
        master.volume.store(0.6_f32.to_bits(), Relaxed);
        let mut voice = Voice::new(
            SamplesBuffer::new(2, 48_000, vec![1.0; 96_000]),
            master.clone(),
            Arc::new(Controls::default()),
            0,
        );
        let initial = voice.next().unwrap();
        voice.next();
        master.request_duck(0.25, 0.2);
        let transition: Vec<_> = voice.by_ref().take(19_200).collect();
        let end = *transition.last().unwrap();
        assert!((initial - 0.6 * FRAC_1_SQRT_2).abs() < 1e-6);
        assert!((end - initial * 0.25).abs() < 1e-5);
        assert!(
            transition
                .windows(2)
                .all(|samples| samples[1] <= samples[0] + 1e-6)
        );
        assert_eq!(f32::from_bits(master.volume.load(Relaxed)), 0.6);
        master.request_pause(true, 0.0);
        master.request_duck(1.0, 0.1);
        let paused_at = voice.controls.frames.load(Relaxed);
        assert!(voice.by_ref().take(12_000).all(|sample| sample == 0.0));
        master.request_interruption_pause(false, 0.0);
        assert!(voice.by_ref().take(64).all(|sample| sample == 0.0));
        assert_eq!(voice.controls.frames.load(Relaxed), paused_at);
        master.request_pause(false, 0.0);
        assert!((voice.next().unwrap() - initial).abs() < 1e-5);
        assert_eq!(f32::from_bits(master.volume.load(Relaxed)), 0.6);
    }

    /// Loudness of a tone while a song is softened, relative to its full sound.
    fn softened(frequency: f32) -> f32 {
        let rate = 48_000;
        let tone = |frames: usize| -> Vec<f32> {
            (0..frames)
                .map(|frame| {
                    let time = frame as f32 / rate as f32;
                    0.5 * (time * frequency * std::f32::consts::TAU).sin()
                })
                .collect()
        };
        let controls = Arc::new(Controls::default());
        let source = SamplesBuffer::new(1, rate, tone(rate as usize * 3));
        let mut voice = Voice::new(source, Arc::new(Master::default()), controls.clone(), 0);
        let loudness = |samples: Vec<f32>| {
            (samples.iter().map(|sample| sample * sample).sum::<f32>() / samples.len() as f32)
                .sqrt()
        };
        let full = loudness(voice.by_ref().take(24_000).collect());
        controls.request_soften(1.0, 0.5);
        voice.by_ref().take(48_000).for_each(drop);
        loudness(voice.by_ref().take(24_000).collect()) / full
    }

    #[test]
    fn a_softened_song_is_quieter_and_less_bright_and_returns_to_its_exact_sound() {
        let (bass, treble) = (softened(110.0), softened(8_000.0));
        assert!((0.60..0.72).contains(&bass), "{bass}");
        assert!((0.25..0.50).contains(&treble), "{treble}");

        let controls = Arc::new(Controls::default());
        let source = SamplesBuffer::new(2, 1_000, vec![0.5; 12_000]);
        let mut voice = Voice::new(source, Arc::new(Master::default()), controls.clone(), 0);
        let before = voice.next().unwrap();
        controls.request_soften(1.0, 1.0);
        let down: Vec<_> = voice.by_ref().take(2_999).collect();
        assert!(
            down.windows(2)
                .all(|pair| (pair[1] - pair[0]).abs() < 0.002)
        );
        assert!(*down.last().unwrap() < before * 0.75);
        controls.request_soften(0.0, 0.5);
        let up: Vec<_> = voice.by_ref().take(3_000).collect();
        assert!(up.windows(2).all(|pair| (pair[1] - pair[0]).abs() < 0.002));
        assert_eq!(*up.last().unwrap(), before, "the full sound is untouched");
        controls.request_soften(f32::NAN, f32::NAN);
        assert_eq!(voice.next().unwrap(), before);
    }

    #[test]
    fn listening_time_counts_what_was_heard_and_not_the_position() {
        let deck = |offset, heard, frames| {
            let controls = Arc::new(Controls::default());
            controls.frames.store(frames, Relaxed);
            Deck {
                path: PathBuf::new(),
                clip: None,
                duration: Some(Duration::from_secs(200)),
                offset: Duration::from_secs(offset),
                rate: 1_000,
                controls,
                level: None,
                heard: Duration::from_secs(heard),
            }
        };
        // Started at its strong part, forty seconds in.
        let late = deck(40, 0, 5_000);
        assert_eq!(late.position(), Duration::from_secs(45));
        assert_eq!(late.listened(), Duration::from_secs(5));
        // Moved to 150 seconds after twelve seconds of listening.
        let moved = deck(150, 12, 3_000);
        assert_eq!(moved.position(), Duration::from_secs(153));
        assert_eq!(moved.listened(), Duration::from_secs(15));
    }

    #[test]
    fn a_song_can_start_later_and_falls_back_to_its_beginning() {
        let mut source = SamplesBuffer::new(1, 1_000, vec![0.5; 10_000]);
        assert!(Player::skip_to(&mut source, 4.0));
        assert_eq!(source.count(), 6_000);
        for start in [0.0, -3.0, f32::NAN, f32::INFINITY] {
            let mut source = SamplesBuffer::new(1, 1_000, vec![0.5; 10_000]);
            assert!(Player::skip_to(&mut source, start), "{start}");
            assert_eq!(source.count(), 10_000);
        }
        assert_eq!(
            Entry::from(2.5),
            Entry {
                fade: 2.5,
                start: 0.0
            }
        );
    }

    #[test]
    fn saved_display_names_migrate_without_merging_different_outputs() {
        let unique = OutputDevice {
            id: "wasapi:{hardware-id}".into(),
            name: "USB headphones".into(),
        };
        assert!(matches_output_id(&unique, "USB headphones"));
        assert!(matches_output_id(&unique, "wasapi:{hardware-id}"));
        assert!(!matches_output_id(&unique, "USB speakers"));
        let duplicate = OutputDevice {
            id: "USB audio\x002".into(),
            name: "USB audio (2)".into(),
        };
        assert!(matches_output_id(&duplicate, "USB audio\x002"));
        assert!(!matches_output_id(&duplicate, "USB audio\x001"));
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
    fn overlap_has_an_audible_midpoint_dip_and_keeps_stereo_and_peak_bounds() {
        let mut old = test_voice(0);
        let mut new = test_voice(480);
        old.controls.release_frames.store(480, Relaxed);
        for frame in 0..480 {
            let a = old.next().unwrap();
            let b = new.next().unwrap();
            assert_eq!(old.next(), Some(a));
            assert_eq!(new.next(), Some(b));
            assert!((a + b - FRAC_1_SQRT_2).abs() < 1.0e-6);
            assert!(a * a + b * b <= 0.500001);
            if frame == 240 {
                assert!((a - 0.5 * FRAC_1_SQRT_2).abs() < 1.0e-6);
                assert!((b - a).abs() < 1.0e-6);
                assert!((a * a + b * b - 0.25).abs() < 1.0e-6);
            }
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
        assert!((voice.next().unwrap() - 0.5 * FRAC_1_SQRT_2).abs() < 1.0e-6);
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
        let combined_level = |a: &mut Voice<SamplesBuffer>, b: &mut Voice<SamplesBuffer>| {
            let x = a.next().unwrap();
            let y = b.next().unwrap();
            assert_eq!(a.next(), Some(x));
            assert_eq!(b.next(), Some(y));
            (x + y).powi(2)
        };
        master.request_pause(true, 0.01);
        let mut before = 0.5;
        for _ in 0..240 {
            let now = combined_level(&mut old, &mut new);
            assert!(now <= before);
            before = now;
        }
        assert!((before - 0.125).abs() < 1e-5);
        master.request_pause(false, 0.01);
        let reversed = combined_level(&mut old, &mut new);
        assert!(reversed > before && reversed - before < 0.005);
        master.request_pause(true, 0.01);
        for _ in 0..241 {
            combined_level(&mut old, &mut new);
        }
        let paused_at = old.frames;
        for _ in 0..100 {
            assert_eq!(combined_level(&mut old, &mut new), 0.0);
        }
        assert_eq!((old.frames, new.frames), (paused_at, paused_at));
        master.request_pause(false, 0.01);
        for _ in 0..480 {
            let now = combined_level(&mut old, &mut new);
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
