//! Bardwidth v0.23.0 | Per-session output peaks with game ownership and call separation.

use super::super::{AudioOutput, AudioScope, process::GameFamily};
use libpulse_binding as pulse;
use pulse::callbacks::ListResult;
use pulse::context::{Context, FlagSet as ContextFlags, State as ContextState};
use pulse::def::BufferAttr;
use pulse::mainloop::standard::{IterateResult, Mainloop};
use pulse::proplist::Proplist;
use pulse::proplist::properties::{APPLICATION_PROCESS_ID, MEDIA_ROLE};
use pulse::sample::{Format, Spec};
use pulse::stream::{FlagSet, PeekResult, State as StreamState, Stream};
use std::cell::RefCell;
use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use std::rc::Rc;
use std::time::{Duration, Instant};

const MAX_METERS: usize = 16;
const MAX_GAME_METERS: usize = 8;
const MAX_ITEMS: usize = 512;
const REFRESH: Duration = Duration::from_secs(1);
const PEAK_FRESHNESS: Duration = Duration::from_millis(1500);
const PEAK_THRESHOLD: f32 = 0.000_03;

#[derive(Clone, Default)]
struct Sink {
    name: String,
    monitor: Option<String>,
    muted: bool,
    port: Option<String>,
}

impl Sink {
    fn identity(&self) -> String {
        format!(
            "pulse:{}:{}",
            self.name,
            self.port.as_deref().unwrap_or_default()
        )
    }
}

#[derive(Clone, Default)]
struct Input {
    index: u32,
    sink: u32,
    client: Option<u32>,
    process: Option<u32>,
    role: Option<String>,
    corked: bool,
    muted: bool,
}

#[derive(Default)]
struct CommunicationSource {
    client: Option<u32>,
    process: Option<u32>,
    role: Option<String>,
    corked: bool,
}

fn source_call_activity(
    sources: &[CommunicationSource],
    clients: &HashMap<u32, u32>,
) -> Option<bool> {
    let mut complete = true;
    for source in sources {
        if !call_role(source.role.as_deref(), source.corked) {
            continue;
        }
        let process = source.process.or_else(|| {
            source
                .client
                .and_then(|client| clients.get(&client).copied())
        });
        match process {
            Some(process) if process != std::process::id() => return Some(true),
            Some(_) => {}
            None => complete = false,
        }
    }
    complete.then_some(false)
}

fn call_role(role: Option<&str>, corked: bool) -> bool {
    !corked && role.is_some_and(|role| matches!(role, "phone" | "communication" | "communications"))
}

impl Input {
    fn process_id(&self, clients: &HashMap<u32, u32>) -> Option<u32> {
        self.process
            .or_else(|| self.client.and_then(|client| clients.get(&client).copied()))
    }

    fn own(&self, clients: &HashMap<u32, u32>) -> Option<bool> {
        self.process_id(clients)
            .map(|process| process == std::process::id())
    }

    fn call(&self) -> bool {
        call_role(self.role.as_deref(), self.corked)
    }

    fn plays_game(&self, clients: &HashMap<u32, u32>, game: &GameFamily) -> bool {
        !self.corked
            && !self.muted
            && !self.call()
            && self.own(clients) == Some(false)
            && self
                .process_id(clients)
                .and_then(|process| game.ownership(process))
                == Some(true)
    }
}

#[derive(Default)]
struct Batch {
    sinks: HashMap<u32, Sink>,
    inputs: Vec<Input>,
    clients: HashMap<u32, u32>,
    communication_sources: Vec<CommunicationSource>,
    default_sink: Option<String>,
    done: [bool; 5],
    failed: bool,
    sources_failed: bool,
}

impl Batch {
    fn complete(&self) -> bool {
        self.done.iter().all(|done| *done)
    }

    fn selected_sinks(&self, scope: AudioScope, output: &AudioOutput) -> Option<HashSet<u32>> {
        if scope == AudioScope::AnyOutput {
            return Some(self.sinks.keys().copied().collect());
        }
        let matches: Vec<_> = self
            .sinks
            .iter()
            .filter(|(_, sink)| match output {
                AudioOutput::Unavailable => false,
                AudioOutput::SystemDefault => Some(&sink.name) == self.default_sink.as_ref(),
                AudioOutput::Device(device) => {
                    if device.id.starts_with("pulse:") {
                        device.id == sink.identity()
                    } else if matches!(device.name.as_str(), "default" | "pulse" | "pipewire") {
                        Some(&sink.name) == self.default_sink.as_ref()
                    } else {
                        device.id == sink.name || device.name == sink.name
                    }
                }
            })
            .map(|(index, _)| *index)
            .collect();
        (matches.len() == 1).then(|| matches.into_iter().collect())
    }
}

struct Meter {
    stream: Stream,
    sink: u32,
    peak: Option<(Instant, f32)>,
}

impl Meter {
    fn new(context: &mut Context, input: &Input, sink: &Sink) -> Option<Self> {
        let monitor = sink.monitor.as_deref()?;
        let sample = Spec {
            format: Format::FLOAT32NE,
            channels: 1,
            rate: 20,
        };
        let mut properties = Proplist::new()?;
        properties.set_str(MEDIA_ROLE, "filter").ok()?;
        let mut stream = Stream::new_with_proplist(
            context,
            "Bardwidth output level",
            &sample,
            None,
            &mut properties,
        )?;
        stream.set_monitor_stream(input.index).ok()?;
        let attributes = BufferAttr {
            maxlength: 40,
            tlength: u32::MAX,
            prebuf: u32::MAX,
            minreq: u32::MAX,
            fragsize: 4,
        };
        // Never pass a default capture device. PEAK_DETECT emits levels at 20 Hz, not audio.
        stream
            .connect_record(
                Some(monitor),
                Some(&attributes),
                FlagSet::PEAK_DETECT
                    | FlagSet::ADJUST_LATENCY
                    | FlagSet::DONT_MOVE
                    | FlagSet::DONT_INHIBIT_AUTO_SUSPEND,
            )
            .ok()?;
        Some(Self {
            stream,
            sink: input.sink,
            peak: None,
        })
    }

    /// The highest level that arrived since the last call. Nothing arrived means no value.
    fn drain(&mut self) -> Result<Option<f32>, ()> {
        if self.stream.get_state() != StreamState::Ready {
            return Err(());
        }
        let mut latest = None::<f32>;
        for _ in 0..40 {
            match self.stream.peek() {
                Ok(PeekResult::Data(bytes)) => {
                    for sample in bytes.as_chunks::<4>().0.iter().take(40) {
                        let peak = f32::from_ne_bytes(*sample);
                        if peak.is_finite() && (0.0..=1.0).contains(&peak) {
                            latest = Some(latest.unwrap_or(0.0).max(peak));
                        }
                    }
                }
                Ok(PeekResult::Hole(_)) => {}
                Ok(PeekResult::Empty) => break,
                Err(_) => return Err(()),
            }
            if self.stream.discard().is_err() {
                return Err(());
            }
        }
        Ok(latest)
    }

    fn read(&mut self, now: Instant) -> Option<bool> {
        if let Some(peak) = self.drain().ok()? {
            self.peak = Some((now, peak));
        }
        self.peak
            .filter(|(observed, _)| now.saturating_duration_since(*observed) <= PEAK_FRESHNESS)
            .map(|(_, peak)| peak > PEAK_THRESHOLD)
    }
}

impl Drop for Meter {
    fn drop(&mut self) {
        let _ = self.stream.disconnect();
    }
}

struct Server {
    meters: HashMap<u32, Meter>,
    game_meters: HashMap<u32, Meter>,
    context: Context,
    mainloop: Mainloop,
    connecting_since: Instant,
    pending: Option<(Instant, Rc<RefCell<Batch>>)>,
    metadata: Option<(Instant, Rc<RefCell<Batch>>)>,
    last_request: Option<Instant>,
}

impl Server {
    fn new() -> Option<Self> {
        let mainloop = Mainloop::new()?;
        let mut context = Context::new(&mainloop, "Bardwidth output activity")?;
        context
            .connect(None, ContextFlags::NOAUTOSPAWN, None)
            .ok()?;
        Some(Self {
            meters: HashMap::new(),
            game_meters: HashMap::new(),
            context,
            mainloop,
            connecting_since: Instant::now(),
            pending: None,
            metadata: None,
            last_request: None,
        })
    }

    fn pump(&mut self) -> bool {
        let began = Instant::now();
        for _ in 0..32 {
            match self.mainloop.iterate(false) {
                IterateResult::Success(0) => break,
                IterateResult::Success(_) => {}
                IterateResult::Err(_) | IterateResult::Quit(_) => return false,
            }
            if began.elapsed() > Duration::from_millis(10) {
                break;
            }
        }
        true
    }

    fn request(&mut self, now: Instant) {
        let batch = Rc::new(RefCell::new(Batch::default()));
        self.pending = Some((now, batch.clone()));
        self.last_request = Some(now);
        let sink_batch = batch.clone();
        self.context.introspect().get_sink_info_list(move |result| {
            let mut batch = sink_batch.borrow_mut();
            match result {
                ListResult::Item(info) if batch.sinks.len() < MAX_ITEMS => {
                    batch.sinks.insert(
                        info.index,
                        Sink {
                            name: info.name.as_deref().unwrap_or_default().to_owned(),
                            monitor: info.monitor_source_name.as_deref().map(str::to_owned),
                            muted: info.mute || info.volume.max().0 == 0,
                            port: info
                                .active_port
                                .as_ref()
                                .and_then(|port| port.name.as_deref())
                                .map(str::to_owned),
                        },
                    );
                }
                ListResult::End => batch.done[0] = true,
                _ => {
                    batch.failed = true;
                    batch.done[0] = true;
                }
            }
        });
        let input_batch = batch.clone();
        self.context
            .introspect()
            .get_sink_input_info_list(move |result| {
                let mut batch = input_batch.borrow_mut();
                match result {
                    ListResult::Item(info) if batch.inputs.len() < MAX_ITEMS => {
                        batch.inputs.push(Input {
                            index: info.index,
                            sink: info.sink,
                            client: info.client,
                            process: info
                                .proplist
                                .get_str(APPLICATION_PROCESS_ID)
                                .and_then(|pid| pid.parse().ok()),
                            role: info
                                .proplist
                                .get_str(MEDIA_ROLE)
                                .map(|role| role.to_ascii_lowercase()),
                            corked: info.corked,
                            muted: info.mute || (info.has_volume && info.volume.max().0 == 0),
                        });
                    }
                    ListResult::End => batch.done[1] = true,
                    _ => {
                        batch.failed = true;
                        batch.done[1] = true;
                    }
                }
            });
        let client_batch = batch.clone();
        self.context
            .introspect()
            .get_client_info_list(move |result| {
                let mut batch = client_batch.borrow_mut();
                match result {
                    ListResult::Item(info) if batch.clients.len() < MAX_ITEMS => {
                        if let Some(process) = info
                            .proplist
                            .get_str(APPLICATION_PROCESS_ID)
                            .and_then(|pid| pid.parse().ok())
                        {
                            batch.clients.insert(info.index, process);
                        }
                    }
                    ListResult::End => batch.done[2] = true,
                    _ => {
                        batch.failed = true;
                        batch.done[2] = true;
                    }
                }
            });
        let source_batch = batch.clone();
        self.context
            .introspect()
            .get_source_output_info_list(move |result| {
                let mut batch = source_batch.borrow_mut();
                match result {
                    ListResult::Item(info) if batch.communication_sources.len() < MAX_ITEMS => {
                        // This reads declared session metadata. No microphone stream is opened.
                        batch.communication_sources.push(CommunicationSource {
                            client: info.client,
                            process: info
                                .proplist
                                .get_str(APPLICATION_PROCESS_ID)
                                .and_then(|pid| pid.parse().ok()),
                            role: info
                                .proplist
                                .get_str(MEDIA_ROLE)
                                .map(|role| role.to_ascii_lowercase()),
                            corked: info.corked,
                        });
                    }
                    ListResult::End => batch.done[4] = true,
                    _ => {
                        batch.sources_failed = true;
                        batch.done[4] = true;
                    }
                }
            });
        self.context.introspect().get_server_info(move |info| {
            let mut batch = batch.borrow_mut();
            batch.default_sink = info.default_sink_name.as_deref().map(str::to_owned);
            batch.done[3] = true;
        });
    }

    fn observe(
        &mut self,
        now: Instant,
        game: &GameFamily,
        scope: AudioScope,
        output: &AudioOutput,
    ) -> (Option<bool>, Option<bool>) {
        if self
            .pending
            .as_ref()
            .is_some_and(|(_, batch)| batch.borrow().complete())
        {
            self.metadata = self.pending.take().map(|(_, batch)| (now, batch));
        }
        if self.pending.is_none()
            && self
                .last_request
                .is_none_or(|last| now.saturating_duration_since(last) >= REFRESH)
        {
            self.request(now);
        }
        let Some((observed, batch)) = &self.metadata else {
            return (None, None);
        };
        if now.saturating_duration_since(*observed) > Duration::from_secs(3) {
            return (None, None);
        }
        let batch = batch.borrow();
        if batch.failed {
            return (None, None);
        }
        let route = batch
            .default_sink
            .as_ref()
            .and_then(|name| batch.sinks.values().find(|sink| sink.name == *name))
            .map(Sink::identity);
        super::super::publish_default_output(route, now);
        let selected = batch.selected_sinks(scope, output);
        self.meters.retain(|index, meter| {
            batch.inputs.iter().any(|input| {
                input.index == *index
                    && input.sink == meter.sink
                    && !input.corked
                    && !input.muted
                    && !input.call()
                    && input.own(&batch.clients) == Some(false)
                    && input
                        .process_id(&batch.clients)
                        .and_then(|pid| game.ownership(pid))
                        == Some(false)
                    && selected
                        .as_ref()
                        .is_some_and(|sinks| sinks.contains(&input.sink))
            }) && !matches!(
                meter.stream.get_state(),
                StreamState::Failed | StreamState::Terminated
            )
        });
        self.game_meters.retain(|index, meter| {
            batch.inputs.iter().any(|input| {
                input.index == *index
                    && input.sink == meter.sink
                    && input.plays_game(&batch.clients, game)
            }) && !matches!(
                meter.stream.get_state(),
                StreamState::Failed | StreamState::Terminated
            )
        });
        for input in &batch.inputs {
            if self.game_meters.len() < MAX_GAME_METERS
                && !self.game_meters.contains_key(&input.index)
                && input.plays_game(&batch.clients, game)
                && let Some(sink) = batch.sinks.get(&input.sink)
                && let Some(meter) = Meter::new(&mut self.context, input, sink)
            {
                self.game_meters.insert(input.index, meter);
            }
        }
        let mut complete = selected.is_some() && game.available();
        let mut audible = false;
        let mut call = false;
        let mut call_complete = true;
        match source_call_activity(&batch.communication_sources, &batch.clients) {
            Some(true) => call = true,
            Some(false) if !batch.sources_failed => {}
            _ => call_complete = false,
        }
        for input in &batch.inputs {
            match input.own(&batch.clients) {
                Some(true) => continue,
                None => {
                    if !input.corked {
                        if input.call() {
                            call_complete = false;
                        } else if selected
                            .as_ref()
                            .is_some_and(|sinks| sinks.contains(&input.sink))
                        {
                            complete = false;
                        }
                    }
                    continue;
                }
                Some(false) => {}
            }
            if input.call() {
                call = true;
                continue;
            }
            if !selected
                .as_ref()
                .is_some_and(|sinks| sinks.contains(&input.sink))
            {
                continue;
            }
            match input
                .process_id(&batch.clients)
                .and_then(|pid| game.ownership(pid))
            {
                Some(false) => {}
                Some(true) => continue,
                None => {
                    complete = false;
                    continue;
                }
            }
            if input.corked || input.muted {
                continue;
            }
            let Some(sink) = batch.sinks.get(&input.sink) else {
                complete = false;
                continue;
            };
            if sink.muted {
                continue;
            }
            if !self.meters.contains_key(&input.index)
                && self.meters.len() < MAX_METERS
                && let Some(meter) = Meter::new(&mut self.context, input, sink)
            {
                self.meters.insert(input.index, meter);
            }
            match self
                .meters
                .get_mut(&input.index)
                .and_then(|meter| meter.read(now))
            {
                Some(true) => audible = true,
                Some(false) => {}
                None => complete = false,
            }
        }
        (
            if audible {
                Some(true)
            } else {
                complete.then_some(false)
            },
            if call {
                Some(true)
            } else {
                call_complete.then_some(false)
            },
        )
    }
}

impl Drop for Server {
    fn drop(&mut self) {
        self.meters.clear();
        self.game_meters.clear();
        self.context.disconnect();
    }
}

pub(super) struct Observer {
    server: Option<Server>,
    last_connect: Option<Instant>,
    game: GameFamily,
    scope: AudioScope,
    output: AudioOutput,
}

impl Observer {
    pub(super) fn new() -> Self {
        Self {
            server: None,
            last_connect: None,
            game: GameFamily::default(),
            scope: AudioScope::default(),
            output: AudioOutput::default(),
        }
    }

    pub(super) fn poll(&mut self) -> (Option<bool>, Option<bool>, &'static str) {
        let now = Instant::now();
        self.game.refresh(now);
        if self.server.is_none()
            && self
                .last_connect
                .is_none_or(|last| now.saturating_duration_since(last) >= Duration::from_secs(10))
        {
            self.last_connect = Some(now);
            self.server = Server::new();
        }
        if let Some(server) = &mut self.server {
            if !server.pump()
                || matches!(
                    server.context.get_state(),
                    ContextState::Failed | ContextState::Terminated
                )
                || (server.context.get_state() != ContextState::Ready
                    && server.connecting_since.elapsed() > Duration::from_secs(3))
                || server
                    .pending
                    .as_ref()
                    .is_some_and(|(sent, _)| sent.elapsed() > Duration::from_secs(3))
            {
                self.server = None;
                super::super::publish_default_output(None, now);
            } else if server.context.get_state() == ContextState::Ready {
                let (audible, calls) = server.observe(now, &self.game, self.scope, &self.output);
                return (
                    audible,
                    calls,
                    if audible.is_some() {
                        "PulseAudio output peaks on the selected scope. Call roles are observed separately."
                    } else {
                        "PulseAudio output levels are unavailable or still connecting. Call roles are separate."
                    },
                );
            }
        }
        (
            None,
            None,
            "PulseAudio or PipeWire-Pulse output observation is unavailable.",
        )
    }

    /// The current level of the followed game's own sound, on any output.
    pub(super) fn game_level(&mut self) -> Option<f32> {
        let server = self.server.as_mut()?;
        if server.game_meters.is_empty() || !server.pump() {
            return None;
        }
        server
            .game_meters
            .values_mut()
            .filter_map(|meter| meter.drain().ok().flatten())
            .reduce(f32::max)
    }

    pub(super) fn configure(
        &mut self,
        process: Option<u32>,
        roots: &[PathBuf],
        scope: AudioScope,
        output: &AudioOutput,
    ) {
        self.game.set_target(process, roots);
        self.scope = scope;
        self.output = output.clone();
    }

    #[cfg(test)]
    fn set_game_process(&mut self, process: Option<u32>) {
        self.game.set_target(process, &[]);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::process::{Child, Command, Stdio};

    #[test]
    fn selected_output_never_broadens_to_every_sink_when_a_route_is_missing() {
        let batch = Batch {
            sinks: HashMap::from([
                (
                    1,
                    Sink {
                        name: "music_route".into(),
                        port: Some("headphones".into()),
                        ..Sink::default()
                    },
                ),
                (
                    2,
                    Sink {
                        name: "desktop_route".into(),
                        ..Sink::default()
                    },
                ),
            ]),
            default_sink: Some("desktop_route".into()),
            ..Batch::default()
        };
        let selected = AudioOutput::Device(crate::audio::OutputDevice {
            id: "pulse:music_route:headphones".into(),
            name: "Music".into(),
        });
        assert_eq!(
            batch.selected_sinks(AudioScope::PlaybackOutput, &selected),
            Some(HashSet::from([1]))
        );
        assert_eq!(
            batch.selected_sinks(AudioScope::PlaybackOutput, &AudioOutput::SystemDefault),
            Some(HashSet::from([2]))
        );
        assert_eq!(
            batch.selected_sinks(AudioScope::PlaybackOutput, &AudioOutput::Unavailable),
            None
        );
        let missing = AudioOutput::Device(crate::audio::OutputDevice {
            id: "pulse:music_route:unplugged".into(),
            name: "Music".into(),
        });
        assert_eq!(
            batch.selected_sinks(AudioScope::PlaybackOutput, &missing),
            None
        );
        assert_eq!(
            batch.selected_sinks(AudioScope::AnyOutput, &missing),
            Some(HashSet::from([1, 2]))
        );
    }

    struct FixturePlayer(Child);

    impl Drop for FixturePlayer {
        fn drop(&mut self) {
            let _ = self.0.kill();
            let _ = self.0.wait();
        }
    }

    struct FixtureSink(String);

    impl Drop for FixtureSink {
        fn drop(&mut self) {
            let _ = Command::new("pactl")
                .args(["unload-module", &self.0])
                .status();
        }
    }

    fn wait_for(
        observer: &mut Observer,
        label: &str,
        expected: impl Fn(Option<bool>, Option<bool>) -> bool,
    ) -> (Option<bool>, Option<bool>) {
        let began = Instant::now();
        loop {
            let (audio, call, status) = observer.poll();
            if expected(audio, call) {
                eprintln!(
                    "{label}: audio={audio:?}, call={call:?}, elapsed={:?}",
                    began.elapsed()
                );
                return (audio, call);
            }
            assert!(
                began.elapsed() < Duration::from_secs(5),
                "{label}: audio={audio:?}, call={call:?}. {status}"
            );
            std::thread::sleep(Duration::from_millis(25));
        }
    }

    #[test]
    #[ignore = "Requires an isolated PulseAudio null sink named bardwidth_fixture_015"]
    fn live_isolated_pulse_levels_calls_and_game_exclusion() {
        assert_eq!(std::env::var("BARDWIDTH_PULSE_FIXTURE").as_deref(), Ok("1"));
        assert!(std::env::var("PULSE_SERVER").is_ok_and(|value| value.starts_with("unix:")));
        let sinks = Command::new("pactl")
            .args(["--format=json", "list", "sinks"])
            .output()
            .unwrap();
        assert!(
            sinks.status.success(),
            "{}",
            String::from_utf8_lossy(&sinks.stderr)
        );
        let sinks: serde_json::Value = serde_json::from_slice(&sinks.stdout).unwrap();
        let sinks = sinks.as_array().unwrap();
        assert_eq!(
            sinks.len(),
            1,
            "The fixture must not contain hardware outputs"
        );
        assert_eq!(sinks[0]["name"], "bardwidth_fixture_015");
        assert_eq!(sinks[0]["driver"], "module-null-sink.c");
        let sources = Command::new("pactl")
            .args(["--format=json", "list", "sources"])
            .output()
            .unwrap();
        assert!(
            sources.status.success(),
            "{}",
            String::from_utf8_lossy(&sources.stderr)
        );
        let sources: serde_json::Value = serde_json::from_slice(&sources.stdout).unwrap();
        let sources = sources.as_array().unwrap();
        assert_eq!(
            sources.len(),
            1,
            "The fixture must not contain hardware inputs"
        );
        assert_eq!(sources[0]["name"], "bardwidth_fixture_015.monitor");
        assert_eq!(sources[0]["driver"], "module-null-sink.c");

        let directory = tempfile::tempdir().unwrap();
        let path = directory.path().join("synthetic-tone.s16le");
        let samples: Vec<u8> = (0..240_000)
            .flat_map(|frame| {
                let phase = frame as f64 * std::f64::consts::TAU * 220.0 / 8000.0;
                ((phase.sin() * 8192.0) as i16).to_le_bytes()
            })
            .collect();
        std::fs::write(&path, samples).unwrap();
        let play_at = |role: &str, device: &str| {
            FixturePlayer(
                Command::new("paplay")
                    .args(["--raw", "--rate=8000", "--channels=1", "--format=s16le"])
                    .arg(format!("--device={device}"))
                    .arg(format!("--property=media.role={role}"))
                    .arg(&path)
                    .stdout(Stdio::null())
                    .stderr(Stdio::null())
                    .spawn()
                    .unwrap(),
            )
        };
        let play = |role: &str| play_at(role, "bardwidth_fixture_015");

        let mut observer = Observer::new();
        wait_for(&mut observer, "quiet server", |audio, call| {
            audio == Some(false) && call == Some(false)
        });
        let music = play("music");
        wait_for(&mut observer, "measured external music", |audio, call| {
            audio == Some(true) && call == Some(false)
        });
        observer.set_game_process(Some(music.0.id()));
        wait_for(&mut observer, "game audio excluded", |audio, call| {
            audio == Some(false) && call == Some(false)
        });
        observer.set_game_process(None);
        wait_for(&mut observer, "external music restored", |audio, _| {
            audio == Some(true)
        });
        drop(music);
        wait_for(&mut observer, "music ended", |audio, _| {
            audio == Some(false)
        });

        let call = play("phone");
        wait_for(&mut observer, "server-declared call", |audio, call| {
            audio == Some(false) && call == Some(true)
        });
        let concurrent_music = play("music");
        wait_for(
            &mut observer,
            "independent media during a call",
            |audio, call| audio == Some(true) && call == Some(true),
        );
        drop(concurrent_music);
        wait_for(
            &mut observer,
            "call remains after media ends",
            |audio, call| audio == Some(false) && call == Some(true),
        );
        observer.set_game_process(Some(call.0.id()));
        wait_for(
            &mut observer,
            "game exclusion preserves call role",
            |audio, call| audio == Some(false) && call == Some(true),
        );
        drop(call);
        wait_for(
            &mut observer,
            "call ended with stale game ownership",
            |audio, call| audio.is_none() && call == Some(false),
        );
        observer.set_game_process(None);
        wait_for(
            &mut observer,
            "ended game ownership cleared",
            |audio, call| audio == Some(false) && call == Some(false),
        );
        let capture_call = FixturePlayer(
            Command::new("parec")
                .args([
                    "--device=bardwidth_fixture_015.monitor",
                    "--raw",
                    "--rate=8000",
                    "--channels=1",
                    "--format=s16le",
                    "--property=media.role=phone",
                ])
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .spawn()
                .unwrap(),
        );
        wait_for(
            &mut observer,
            "communication capture metadata without playback",
            |audio, call| audio == Some(false) && call == Some(true),
        );
        observer.set_game_process(Some(capture_call.0.id()));
        wait_for(
            &mut observer,
            "game exclusion retains communication capture metadata",
            |audio, call| audio == Some(false) && call == Some(true),
        );
        drop(capture_call);
        wait_for(
            &mut observer,
            "communication capture ended with stale game ownership",
            |audio, call| audio.is_none() && call == Some(false),
        );
        observer.set_game_process(None);
        wait_for(
            &mut observer,
            "ended capture ownership cleared",
            |audio, call| audio == Some(false) && call == Some(false),
        );

        let module = Command::new("pactl")
            .args([
                "load-module",
                "module-null-sink",
                "sink_name=bardwidth_fixture_016_other",
            ])
            .output()
            .unwrap();
        assert!(
            module.status.success(),
            "{}",
            String::from_utf8_lossy(&module.stderr)
        );
        let _extra_sink = FixtureSink(String::from_utf8(module.stdout).unwrap().trim().to_owned());
        let other_music = play_at("music", "bardwidth_fixture_016_other");
        observer.configure(
            None,
            &[],
            AudioScope::AnyOutput,
            &AudioOutput::SystemDefault,
        );
        wait_for(
            &mut observer,
            "audio on another virtual output",
            |audio, call| audio == Some(true) && call == Some(false),
        );
        let first = AudioOutput::Device(crate::audio::OutputDevice {
            id: "pulse:bardwidth_fixture_015:".into(),
            name: "First fixture".into(),
        });
        observer.configure(None, &[], AudioScope::PlaybackOutput, &first);
        wait_for(
            &mut observer,
            "other output excluded by selected scope",
            |audio, call| audio == Some(false) && call == Some(false),
        );
        let second = AudioOutput::Device(crate::audio::OutputDevice {
            id: "pulse:bardwidth_fixture_016_other:".into(),
            name: "Second fixture".into(),
        });
        observer.configure(None, &[], AudioScope::PlaybackOutput, &second);
        wait_for(
            &mut observer,
            "selected output changed to other route",
            |audio, call| audio == Some(true) && call == Some(false),
        );
        observer.configure(
            None,
            &[],
            AudioScope::PlaybackOutput,
            &AudioOutput::Unavailable,
        );
        wait_for(
            &mut observer,
            "missing route remains unknown",
            |audio, call| audio.is_none() && call == Some(false),
        );
        observer.configure(None, &[], AudioScope::PlaybackOutput, &first);
        let other_call = play_at("phone", "bardwidth_fixture_016_other");
        wait_for(
            &mut observer,
            "calls remain independent of output scope",
            |audio, call| audio == Some(false) && call == Some(true),
        );
        drop(other_call);
        drop(other_music);
    }

    #[test]
    fn process_identity_excludes_own_streams_and_unknown_is_not_external() {
        let clients = HashMap::from([
            (17, std::process::id()),
            (18, std::process::id().wrapping_add(1)),
        ]);
        assert_eq!(
            Input {
                client: Some(17),
                ..Input::default()
            }
            .own(&clients),
            Some(true)
        );
        assert_eq!(
            Input {
                client: Some(18),
                ..Input::default()
            }
            .own(&clients),
            Some(false)
        );
        assert_eq!(Input::default().own(&clients), None);
        assert_eq!(
            Input {
                process: Some(std::process::id()),
                client: Some(18),
                ..Input::default()
            }
            .own(&clients),
            Some(true)
        );
    }

    #[test]
    fn declared_call_role_requires_an_active_stream_but_not_a_microphone() {
        let mut input = Input {
            role: Some("phone".into()),
            muted: true,
            ..Input::default()
        };
        assert!(input.call());
        input.corked = true;
        assert!(!input.call());
        input.corked = false;
        input.role = Some("music".into());
        assert!(!input.call());
    }

    #[test]
    fn communication_capture_metadata_excludes_own_process_and_preserves_unknown_identity() {
        let clients = HashMap::from([(18, std::process::id().wrapping_add(1))]);
        let mut source = CommunicationSource {
            role: Some("phone".into()),
            ..CommunicationSource::default()
        };
        assert_eq!(
            source_call_activity(std::slice::from_ref(&source), &clients),
            None
        );
        source.process = Some(std::process::id());
        assert_eq!(
            source_call_activity(std::slice::from_ref(&source), &clients),
            Some(false)
        );
        source.process = None;
        source.client = Some(18);
        assert_eq!(
            source_call_activity(std::slice::from_ref(&source), &clients),
            Some(true)
        );
        source.corked = true;
        assert_eq!(
            source_call_activity(std::slice::from_ref(&source), &clients),
            Some(false)
        );
    }
}
