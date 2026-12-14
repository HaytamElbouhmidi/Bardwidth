//! Bardwidth 0.20.0 | Bounded shared sources with typed capture diagnostics.

use super::{
    CaptureIssue, ScreenShareStatus, TextRegion, has_visible_pixels, text_sample_geometry,
};
use ashpd::desktop::{
    PersistMode, ResponseError,
    screencast::{CursorMode, Screencast, SelectSourcesOptions, SourceType},
};
use async_channel::{Receiver, Sender};
use futures_lite::{StreamExt, future};
use image::{Rgb, RgbImage};
use pipewire::{self as pw, properties::properties, spa};
use std::{
    future::Future,
    os::fd::OwnedFd,
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, Ordering},
    },
    time::{Duration, Instant},
};

const SAMPLE_INTERVAL: Duration = Duration::from_millis(250);
const FRESH_FRAME: Duration = Duration::from_millis(1_500);
const SERVICE_TIMEOUT: Duration = Duration::from_secs(15);
const CHOOSER_TIMEOUT: Duration = Duration::from_secs(180);
const MAX_DIMENSION: u32 = 16_384;
const MAX_BUFFER_BYTES: usize = 512 * 1024 * 1024;
const MAX_DRAIN_BUFFERS: usize = 32;
type FrameImages = (RgbImage, [Option<Arc<RgbImage>>; 4]);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct FrameTicket {
    source: u64,
    session: u64,
}

#[derive(Clone)]
pub(super) struct SharedFrame {
    pub(super) image: Arc<RgbImage>,
    queue_images: [Option<Arc<RgbImage>>; 4],
    pub(super) sequence: u64,
    pub(super) generation: u64,
    pub(super) label: &'static str,
    pub(super) captured: Instant,
}

impl SharedFrame {
    pub(super) fn text_image(&self, region: TextRegion) -> Option<&Arc<RgbImage>> {
        match region {
            TextRegion::Full => Some(&self.image),
            TextRegion::QueueBottom => self.queue_images[0].as_ref(),
            TextRegion::QueueTop => self.queue_images[1].as_ref(),
            TextRegion::QueueCenter => self.queue_images[2].as_ref(),
            TextRegion::LeftControls => self.queue_images[3].as_ref(),
        }
    }
}

#[derive(Default)]
struct State {
    generation: u64,
    session_generation: u64,
    session_paused: bool,
    sequence: u64,
    status: ScreenShareStatus,
    frame: Option<SharedFrame>,
}

impl State {
    fn set_session_active(&mut self, active: bool) {
        let paused = !active;
        if self.session_paused == paused {
            return;
        }
        self.session_paused = paused;
        self.session_generation = self.session_generation.wrapping_add(1);
        self.frame = None;
        if active && self.status.active {
            self.status.issue = CaptureIssue::NoRecentFrame;
            self.status.message =
                "Screen sharing is connected. Waiting for a fresh frame after the session resumes."
                    .into();
        }
    }

    fn frame_ticket(&self, source: u64) -> Option<FrameTicket> {
        (self.generation == source && self.status.active && !self.session_paused).then_some(
            FrameTicket {
                source,
                session: self.session_generation,
            },
        )
    }

    fn begin(&mut self) -> u64 {
        self.generation = self.generation.wrapping_add(1);
        self.frame = None;
        self.status.active = false;
        self.status.pending = true;
        self.status.issue = CaptureIssue::PortalPending;
        self.status.message =
            "Choose a game window or screen in the desktop sharing dialog.".into();
        // Restore tokens are single use and must be replaced by the next response.
        self.status.restore_token = None;
        self.status.token_revision = self.status.token_revision.wrapping_add(1);
        self.generation
    }

    fn finish(&mut self, message: String, revoke: bool) {
        self.frame = None;
        self.status.active = false;
        self.status.pending = false;
        self.status.message = message;
        if matches!(
            self.status.issue,
            CaptureIssue::None | CaptureIssue::PortalPending | CaptureIssue::NoRecentFrame
        ) {
            self.status.issue = CaptureIssue::Unavailable;
        }
        if revoke {
            self.status.restore_token = None;
            self.status.token_revision = self.status.token_revision.wrapping_add(1);
        }
    }
}

#[derive(Clone, Default)]
struct Shared(Arc<Mutex<State>>);

impl Shared {
    fn frame_ticket(&self, source: u64) -> Option<FrameTicket> {
        self.0.lock().ok()?.frame_ticket(source)
    }

    fn copy_frame(
        &self,
        ticket: FrameTicket,
        captured: Instant,
        label: &'static str,
        copy: impl FnOnce() -> Option<FrameImages>,
    ) -> bool {
        if self.frame_ticket(ticket.source) != Some(ticket) {
            return false;
        }
        let images = copy();
        let Ok(mut state) = self.0.lock() else {
            return false;
        };
        if state.frame_ticket(ticket.source) != Some(ticket) {
            return false;
        }
        if let Some((image, queue_images)) = images {
            state.status.issue = CaptureIssue::None;
            state.sequence = state.sequence.wrapping_add(1);
            state.frame = Some(SharedFrame {
                image: Arc::new(image),
                queue_images,
                sequence: state.sequence,
                generation: ticket.source,
                label,
                captured,
            });
            state.status.message =
                format!("{label} connected. Game sync follows this source until sharing stops.");
            true
        } else {
            state.frame = None;
            state.status.issue = CaptureIssue::NoUsablePixels;
            state.status.message =
                "The selected source supplied no usable pixels. Waiting for a readable frame."
                    .into();
            false
        }
    }

    fn change(&self, generation: u64, apply: impl FnOnce(&mut State)) {
        if let Ok(mut state) = self.0.lock()
            && state.generation == generation
        {
            apply(&mut state);
        }
    }

    fn frame(&self, now: Instant) -> Option<SharedFrame> {
        let state = self.0.lock().ok()?;
        state
            .frame
            .as_ref()
            .filter(|frame| {
                state.status.active
                    && !state.session_paused
                    && now.saturating_duration_since(frame.captured) < FRESH_FRAME
            })
            .cloned()
    }
}

struct Control {
    stop: Arc<AtomicBool>,
    wake: Sender<()>,
}

impl Drop for Control {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Release);
        let _ = self.wake.try_send(());
    }
}

#[derive(Default)]
pub(super) struct WaylandCapture {
    shared: Shared,
    control: Option<Control>,
}

impl WaylandCapture {
    pub(super) fn set_session_active(&mut self, active: bool) {
        if let Ok(mut state) = self.shared.0.lock() {
            state.set_session_active(active);
        }
    }

    pub(super) fn start(&mut self, restore_token: Option<String>) {
        self.control.take();
        let generation = match self.shared.0.lock() {
            Ok(mut state) => state.begin(),
            Err(_) => return,
        };
        let (wake, cancelled) = async_channel::bounded(1);
        let stop = Arc::new(AtomicBool::new(false));
        self.control = Some(Control {
            stop: stop.clone(),
            wake,
        });
        let shared = self.shared.clone();
        let worker_shared = shared.clone();
        if let Err(error) = std::thread::Builder::new()
            .name("bardwidth-portal".into())
            .spawn(move || {
                let result = future::block_on(portal_session(
                    worker_shared.clone(),
                    generation,
                    restore_token.filter(|token| !token.is_empty() && token.len() <= 8_192),
                    stop.clone(),
                    cancelled,
                ));
                stop.store(true, Ordering::Release);
                if let Err(message) = result {
                    worker_shared.change(generation, |state| state.finish(message, false));
                }
            })
        {
            self.control.take();
            shared.change(generation, |state| {
                state.finish(format!("Could not start screen sharing: {error}"), false)
            });
        }
    }

    pub(super) fn stop(&mut self) {
        self.control.take();
        if let Ok(mut state) = self.shared.0.lock() {
            state.generation = state.generation.wrapping_add(1);
            state.status.issue = CaptureIssue::Disabled;
            state.finish("Screen sharing stopped.".into(), false);
        }
    }

    pub(super) fn status(&self) -> ScreenShareStatus {
        let Ok(state) = self.shared.0.lock() else {
            return ScreenShareStatus {
                message: "Screen sharing stopped after a capture error.".into(),
                ..ScreenShareStatus::default()
            };
        };
        let mut status = state.status.clone();
        if state.session_paused && (status.active || status.pending) {
            status.issue = CaptureIssue::SessionInactive;
            status.message = "The shared source remains selected. Pixel capture is paused while the desktop session is inactive.".into();
        } else if status.message.is_empty() {
            status.message =
                "Choose a game window or screen to enable desktop portal capture.".into();
        } else if status.active
            && state.frame.as_ref().is_some_and(|frame| {
                Instant::now().saturating_duration_since(frame.captured) >= FRESH_FRAME
            })
        {
            status.issue = CaptureIssue::NoRecentFrame;
            status.message =
                "The selected source has not supplied a recent frame. Waiting for fresh pixels."
                    .into();
        }
        status
    }

    pub(super) fn frame(&self) -> Option<SharedFrame> {
        self.shared.frame(Instant::now())
    }

    pub(super) fn selected(&self) -> bool {
        self.shared
            .0
            .lock()
            .is_ok_and(|state| state.status.active || state.status.pending)
    }
}

async fn bounded<T>(
    operation: impl Future<Output = Result<T, ashpd::Error>>,
    cancelled: &Receiver<()>,
    timeout: Duration,
) -> Result<T, String> {
    future::race(
        async { operation.await.map_err(portal_error) },
        future::race(
            async {
                let _ = cancelled.recv().await;
                Err("Screen sharing stopped.".into())
            },
            async {
                async_io::Timer::after(timeout).await;
                Err(
                    "The desktop sharing portal did not respond. Choose a screen to try again."
                        .into(),
                )
            },
        ),
    )
    .await
}

fn portal_error(error: ashpd::Error) -> String {
    match error {
        ashpd::Error::Response(ResponseError::Cancelled)
        | ashpd::Error::Portal(ashpd::PortalError::Cancelled(_)) => {
            "Screen sharing was cancelled or denied. Choose a screen to try again.".into()
        }
        ashpd::Error::Portal(ashpd::PortalError::NotAllowed(_)) => {
            "The desktop denied screen sharing. Allow access in your desktop privacy settings, then choose a screen again.".into()
        }
        ashpd::Error::PortalNotFound(_) => {
            "Screen sharing is unavailable. Install a desktop portal backend that supports ScreenCast, such as xdg-desktop-portal-kde or xdg-desktop-portal-gnome.".into()
        }
        error => format!("Desktop screen sharing is unavailable: {error}"),
    }
}

async fn portal_session(
    shared: Shared,
    generation: u64,
    restore_token: Option<String>,
    stop: Arc<AtomicBool>,
    cancelled: Receiver<()>,
) -> Result<(), String> {
    // A dedicated bus connection also closes a session whose creation was cancelled
    // before the portal returned its handle.
    let connection = bounded(
        async {
            ashpd::zbus::Connection::session()
                .await
                .map_err(ashpd::Error::from)
        },
        &cancelled,
        SERVICE_TIMEOUT,
    )
    .await?;
    let result = portal_session_connected(
        connection.clone(),
        shared,
        generation,
        restore_token,
        stop.clone(),
        cancelled,
    )
    .await;
    stop.store(true, Ordering::Release);
    future::race(
        async {
            let _ = connection.close().await;
        },
        async {
            async_io::Timer::after(Duration::from_secs(2)).await;
        },
    )
    .await;
    result
}

async fn portal_session_connected(
    connection: ashpd::zbus::Connection,
    shared: Shared,
    generation: u64,
    restore_token: Option<String>,
    stop: Arc<AtomicBool>,
    cancelled: Receiver<()>,
) -> Result<(), String> {
    let portal = bounded(
        Screencast::with_connection(connection),
        &cancelled,
        SERVICE_TIMEOUT,
    )
    .await?;
    let session = bounded(
        portal.create_session(Default::default()),
        &cancelled,
        SERVICE_TIMEOUT,
    )
    .await?;
    let result = async {
        let sources = bounded(portal.available_source_types(), &cancelled, SERVICE_TIMEOUT).await?
            & (SourceType::MONITOR | SourceType::WINDOW);
        if sources.is_empty() {
            return Err("The desktop portal does not support sharing a window or screen.".into());
        }
        let mut options = SelectSourcesOptions::default()
            .set_sources(sources)
            .set_multiple(false);
        if portal.version() >= 2 {
            let cursors = bounded(portal.available_cursor_modes(), &cancelled, SERVICE_TIMEOUT).await?;
            let cursor = [CursorMode::HIDDEN, CursorMode::EMBEDDED, CursorMode::METADATA]
                .into_iter()
                .find(|mode| cursors.contains(*mode));
            options = options.set_cursor_mode(cursor);
        }
        if portal.version() >= 4 {
            options = options
                .set_persist_mode(PersistMode::ExplicitlyRevoked)
                .set_restore_token(restore_token.as_deref());
        }
        let closed = bounded(session.receive_closed(), &cancelled, SERVICE_TIMEOUT).await?;
        futures_lite::pin!(closed);
        bounded(portal.select_sources(&session, options), &cancelled, SERVICE_TIMEOUT)
            .await?
            .response()
            .map_err(portal_error)?;
        let response = bounded(
            portal.start(&session, None, Default::default()),
            &cancelled,
            CHOOSER_TIMEOUT,
        )
        .await?
        .response()
        .map_err(portal_error)?;
        let source = response
            .streams()
            .first()
            .ok_or_else(|| "No screen was selected in the desktop sharing dialog.".to_owned())?;
        let label = if source.source_type().is_some_and(|kind| kind.contains(SourceType::WINDOW)) {
            "Shared game window"
        } else {
            "Shared screen"
        };
        let token = response.restore_token().map(ToOwned::to_owned);
        shared.change(generation, |state| {
            state.status.restore_token = token;
            state.status.token_revision = state.status.token_revision.wrapping_add(1);
            state.status.message = "Connecting to the selected screen through PipeWire.".into();
        });
        let fd = bounded(
            portal.open_pipe_wire_remote(&session, Default::default()),
            &cancelled,
            SERVICE_TIMEOUT,
        )
        .await?;
        let node = source.pipe_wire_node_id();
        let serial = source.pipewire_serial();
        let (finished, receiver) = async_channel::bounded(1);
        let capture_shared = shared.clone();
        let capture_stop = stop.clone();
        std::thread::Builder::new()
            .name("bardwidth-pipewire".into())
            .spawn(move || {
                let result = capture_pipewire(fd, node, serial, capture_shared, generation, label, capture_stop);
                let _ = finished.try_send(result);
            })
            .map_err(|error| format!("Could not start PipeWire capture: {error}"))?;
        shared.change(generation, |state| {
            state.status.active = true;
            state.status.pending = false;
            if state.status.issue == CaptureIssue::PortalPending {
                state.status.issue = CaptureIssue::NoRecentFrame;
            }
            state.status.message = "Waiting for the first frame from the selected source.".into();
        });
        future::race(
            async {
                receiver.recv().await.unwrap_or_else(|_| Err("The PipeWire capture worker stopped.".into()))
            },
            future::race(
                async {
                    let _ = cancelled.recv().await;
                    Err("Screen sharing stopped.".into())
                },
                async {
                    let _ = closed.next().await;
                    shared.change(generation, |state| {
                        state.status.issue = CaptureIssue::SourceClosed;
                        state.finish("Screen sharing ended in the desktop portal. Choose a screen to reconnect.".into(), true)
                    });
                    Ok(())
                },
            ),
        )
        .await
    }
    .await;
    stop.store(true, Ordering::Release);
    // Closing also dismisses a pending chooser and revokes the PipeWire remote.
    future::race(
        async {
            let _ = session.close().await;
        },
        async {
            async_io::Timer::after(Duration::from_secs(2)).await;
        },
    )
    .await;
    result
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct PixelFormat {
    bytes: usize,
    rgb: [usize; 3],
}

impl PixelFormat {
    fn from_spa(format: spa::param::video::VideoFormat) -> Option<Self> {
        use spa::param::video::VideoFormat as F;
        let (bytes, rgb) = match format {
            F::RGB => (3, [0, 1, 2]),
            F::BGR => (3, [2, 1, 0]),
            F::RGBx | F::RGBA => (4, [0, 1, 2]),
            F::BGRx | F::BGRA => (4, [2, 1, 0]),
            F::xRGB | F::ARGB => (4, [1, 2, 3]),
            F::xBGR | F::ABGR => (4, [3, 2, 1]),
            _ => return None,
        };
        Some(Self { bytes, rgb })
    }
}

/// Read only the bounded preview pixels from a validated mapped video buffer.
fn preview_region(
    bytes: &[u8],
    offset: usize,
    size: usize,
    stride: i32,
    dimensions: [u32; 2],
    format: PixelFormat,
    region: TextRegion,
) -> Option<RgbImage> {
    let [width, height] = dimensions;
    if width == 0
        || height == 0
        || width > MAX_DIMENSION
        || height > MAX_DIMENSION
        || bytes.is_empty()
        || bytes.len() > MAX_BUFFER_BYTES
        || stride < 0
    {
        return None;
    }
    let row_bytes = (width as usize).checked_mul(format.bytes)?;
    let stride = if stride == 0 {
        row_bytes
    } else {
        stride as usize
    };
    if stride < row_bytes {
        return None;
    }
    let required = (height as usize - 1)
        .checked_mul(stride)?
        .checked_add(row_bytes)?;
    let offset = offset % bytes.len();
    let end = offset.checked_add(size)?;
    if required > size || end > bytes.len() {
        return None;
    }
    let ([left, top, area_width, area_height], [sample_width, sample_height]) =
        text_sample_geometry(width, height, region);
    let mut result = RgbImage::new(u32::from(sample_width), u32::from(sample_height));
    for (x, y, pixel) in result.enumerate_pixels_mut() {
        let source_x = (u64::from(left)
            + (u64::from(x) * u64::from(area_width)) / u64::from(sample_width))
            as usize;
        let source_y = (u64::from(top)
            + (u64::from(y) * u64::from(area_height)) / u64::from(sample_height))
            as usize;
        let index = offset + source_y * stride + source_x * format.bytes;
        *pixel = Rgb(format.rgb.map(|channel| bytes[index + channel]));
    }
    has_visible_pixels(
        result.len() / 3,
        result
            .pixels()
            .map(|pixel| *pixel.0.iter().max().unwrap_or(&0)),
    )
    .then_some(result)
}

#[cfg(test)]
fn preview(
    bytes: &[u8],
    offset: usize,
    size: usize,
    stride: i32,
    width: u32,
    height: u32,
    format: PixelFormat,
) -> Option<RgbImage> {
    preview_region(
        bytes,
        offset,
        size,
        stride,
        [width, height],
        format,
        TextRegion::Full,
    )
}

struct PipewireData {
    info: spa::param::video::VideoInfoRaw,
    format: Option<PixelFormat>,
    shared: Shared,
    generation: u64,
    label: &'static str,
    last_sample: Option<Instant>,
    sample_session: Option<u64>,
    failure: Arc<Mutex<Option<String>>>,
    streamed: bool,
}

#[derive(Default)]
struct FirstFrameWait {
    began: Option<Instant>,
    received: bool,
}

impl FirstFrameWait {
    fn timed_out(&mut self, now: Instant, active: bool, received: bool) -> bool {
        self.received |= received;
        if self.received || !active {
            self.began = None;
            return false;
        }
        let began = *self.began.get_or_insert(now);
        now.saturating_duration_since(began) >= SERVICE_TIMEOUT
    }
}

impl PipewireData {
    fn fail(&self, message: String) {
        self.shared.change(self.generation, |state| {
            state.status.issue = CaptureIssue::Unavailable
        });
        if let Ok(mut failure) = self.failure.lock() {
            *failure = Some(message);
        }
    }

    fn unsupported(&self, message: String) {
        self.fail(message);
        self.shared.change(self.generation, |state| {
            state.status.issue = CaptureIssue::Unsupported
        });
    }

    fn unavailable(&self, message: &str) {
        self.shared.change(self.generation, |state| {
            state.frame = None;
            state.status.issue = CaptureIssue::NoRecentFrame;
            state.status.message = message.to_owned();
        });
    }
}

fn serialize(object: spa::pod::Object) -> Result<Vec<u8>, String> {
    spa::pod::serialize::PodSerializer::serialize(
        std::io::Cursor::new(Vec::new()),
        &spa::pod::Value::Object(object),
    )
    .map(|result| result.0.into_inner())
    .map_err(|error| format!("Could not describe the PipeWire video format: {error}"))
}

fn mapped_buffer_params() -> Result<Vec<u8>, String> {
    let memory = (1 << spa::buffer::DataType::MemPtr.as_raw())
        | (1 << spa::buffer::DataType::MemFd.as_raw());
    serialize(spa::pod::object!(
        spa::utils::SpaTypes::ObjectParamBuffers,
        spa::param::ParamType::Buffers,
        spa::pod::Property::new(
            spa::sys::SPA_PARAM_BUFFERS_dataType,
            spa::pod::Value::Choice(spa::pod::ChoiceValue::Int(spa::utils::Choice(
                spa::utils::ChoiceFlags::empty(),
                spa::utils::ChoiceEnum::Flags {
                    default: memory,
                    flags: vec![]
                },
            ))),
        ),
    ))
}

fn video_params() -> Result<Vec<u8>, String> {
    use spa::param::{
        format::{FormatProperties as P, MediaSubtype, MediaType},
        video::VideoFormat as F,
    };
    serialize(spa::pod::object!(
        spa::utils::SpaTypes::ObjectParamFormat,
        spa::param::ParamType::EnumFormat,
        spa::pod::property!(P::MediaType, Id, MediaType::Video),
        spa::pod::property!(P::MediaSubtype, Id, MediaSubtype::Raw),
        spa::pod::property!(
            P::VideoFormat,
            Choice,
            Enum,
            Id,
            F::BGRx,
            F::BGRx,
            F::RGBx,
            F::BGRA,
            F::RGBA,
            F::RGB,
            F::BGR,
            F::xRGB,
            F::xBGR,
            F::ARGB,
            F::ABGR
        ),
        spa::pod::property!(
            P::VideoSize,
            Choice,
            Range,
            Rectangle,
            spa::utils::Rectangle {
                width: 640,
                height: 360
            },
            spa::utils::Rectangle {
                width: 1,
                height: 1
            },
            spa::utils::Rectangle {
                width: MAX_DIMENSION,
                height: MAX_DIMENSION
            }
        ),
        spa::pod::property!(
            P::VideoFramerate,
            Choice,
            Range,
            Fraction,
            spa::utils::Fraction { num: 4, denom: 1 },
            spa::utils::Fraction { num: 0, denom: 1 },
            spa::utils::Fraction {
                num: 1000,
                denom: 1
            }
        ),
    ))
}

fn capture_pipewire(
    fd: OwnedFd,
    node: u32,
    serial: Option<u64>,
    shared: Shared,
    generation: u64,
    label: &'static str,
    stop: Arc<AtomicBool>,
) -> Result<(), String> {
    pw::init();
    let mainloop = pw::main_loop::MainLoopRc::new(None).map_err(|error| error.to_string())?;
    let context =
        pw::context::ContextRc::new(&mainloop, None).map_err(|error| error.to_string())?;
    let core = context
        .connect_fd_rc(fd, None)
        .map_err(|error| error.to_string())?;
    let failure = Arc::new(Mutex::new(None::<String>));
    let core_failure = failure.clone();
    let _core_listener = core
        .add_listener_local()
        .error(move |_, _, _, message| {
            if let Ok(mut failure) = core_failure.lock() {
                *failure = Some(format!("PipeWire screen capture failed: {message}"));
            }
        })
        .register();
    let mut properties = properties! {
        *pw::keys::MEDIA_TYPE => "Video",
        *pw::keys::MEDIA_CATEGORY => "Capture",
        *pw::keys::MEDIA_ROLE => "Screen",
    };
    // New portals provide a stable serial because PipeWire may reuse node IDs.
    if let Some(serial) = serial {
        properties.insert(*pw::keys::TARGET_OBJECT, serial.to_string());
    }
    let stream = pw::stream::StreamBox::new(&core, "Bardwidth game context", properties)
        .map_err(|error| error.to_string())?;
    let data = PipewireData {
        info: Default::default(),
        format: None,
        shared: shared.clone(),
        generation,
        label,
        last_sample: None,
        sample_session: None,
        failure: failure.clone(),
        streamed: false,
    };
    let _listener = stream
        .add_local_listener_with_user_data(data)
        .state_changed(|_, data, _, state| match state {
            pw::stream::StreamState::Error(message) => {
                data.fail(format!("PipeWire screen capture failed: {message}"))
            }
            pw::stream::StreamState::Unconnected if data.streamed => data.fail(
                "The selected PipeWire source disconnected. Choose a screen to reconnect.".into(),
            ),
            pw::stream::StreamState::Paused => data.unavailable(
                "Screen sharing is connected. Waiting for the selected source to produce a frame.",
            ),
            pw::stream::StreamState::Streaming => data.streamed = true,
            _ => {}
        })
        .param_changed(|stream, data, id, param| {
            if id != spa::param::ParamType::Format.as_raw() {
                return;
            }
            let Some(param) = param else {
                data.format = None;
                data.unavailable("The shared source is changing video format.");
                return;
            };
            if spa::param::format_utils::parse_format(param).ok()
                != Some((
                    spa::param::format::MediaType::Video,
                    spa::param::format::MediaSubtype::Raw,
                ))
                || data.info.parse(param).is_err()
            {
                data.unsupported("The shared source returned an unsupported video format.".into());
                return;
            }
            data.format = PixelFormat::from_spa(data.info.format());
            if data.format.is_none() {
                data.unsupported(
                    "The shared source does not provide a supported RGB video format.".into(),
                );
                return;
            }
            match mapped_buffer_params().and_then(|bytes| {
                let pod = spa::pod::Pod::from_bytes(&bytes)
                    .ok_or("Invalid PipeWire buffer description")?;
                stream
                    .update_params(&mut [pod])
                    .map_err(|error| error.to_string())
            }) {
                Ok(()) => {}
                Err(error) => data.fail(format!(
                    "PipeWire cannot provide readable screen buffers: {error}"
                )),
            }
        })
        .process(|stream, data| {
            let Some(mut buffer) = stream.dequeue_buffer() else {
                return;
            };
            let Some(ticket) = data.shared.frame_ticket(data.generation) else {
                data.last_sample = None;
                data.sample_session = None;
                return;
            };
            if data.sample_session != Some(ticket.session) {
                data.last_sample = None;
                if ticket.session != 0 {
                    // Return buffers queued before resume without reading their pixels.
                    drop(buffer);
                    for _ in 0..MAX_DRAIN_BUFFERS {
                        let Some(queued) = stream.dequeue_buffer() else {
                            data.sample_session = Some(ticket.session);
                            break;
                        };
                        drop(queued);
                    }
                    return;
                }
                data.sample_session = Some(ticket.session);
            }
            let now = Instant::now();
            if data
                .last_sample
                .is_some_and(|last| now.saturating_duration_since(last) < SAMPLE_INTERVAL)
            {
                return;
            }
            data.last_sample = Some(now);
            let Some(format) = data.format else { return };
            let planes = buffer.datas_mut();
            if planes.len() != 1 {
                data.unavailable("The shared source returned an unsupported multiplane buffer.");
                data.shared.change(data.generation, |state| {
                    state.status.issue = CaptureIssue::Unsupported
                });
                return;
            }
            let plane = &mut planes[0];
            if !matches!(
                plane.type_(),
                spa::buffer::DataType::MemPtr | spa::buffer::DataType::MemFd
            ) || !plane.flags().contains(spa::buffer::DataFlags::READABLE)
                || plane.as_raw().chunk.is_null()
                || plane.as_raw().maxsize as usize > MAX_BUFFER_BYTES
                || plane
                    .chunk()
                    .flags()
                    .contains(spa::buffer::ChunkFlags::CORRUPTED)
            {
                data.unavailable("Waiting for a readable frame from the shared source.");
                return;
            }
            let (offset, size, stride) = (
                plane.chunk().offset() as usize,
                plane.chunk().size() as usize,
                plane.chunk().stride(),
            );
            data.shared.copy_frame(ticket, now, data.label, || {
                plane.data().and_then(|bytes| {
                    let dimensions = [data.info.size().width, data.info.size().height];
                    let full = preview_region(
                        bytes,
                        offset,
                        size,
                        stride,
                        dimensions,
                        format,
                        TextRegion::Full,
                    )?;
                    let focused = [
                        TextRegion::QueueBottom,
                        TextRegion::QueueTop,
                        TextRegion::QueueCenter,
                        TextRegion::LeftControls,
                    ]
                    .map(|region| {
                        preview_region(bytes, offset, size, stride, dimensions, format, region)
                            .map(Arc::new)
                    });
                    Some((full, focused))
                })
            });
        })
        .register()
        .map_err(|error| error.to_string())?;
    let values = video_params()?;
    let format = spa::pod::Pod::from_bytes(&values).ok_or("Invalid PipeWire video description")?;
    stream
        .connect(
            spa::utils::Direction::Input,
            if serial.is_some() { None } else { Some(node) },
            pw::stream::StreamFlags::AUTOCONNECT | pw::stream::StreamFlags::MAP_BUFFERS,
            &mut [format],
        )
        .map_err(|error| format!("Could not connect to the selected PipeWire source: {error}"))?;
    let mut first_frame = FirstFrameWait::default();
    while !stop.load(Ordering::Acquire) {
        if mainloop
            .loop_()
            .iterate(pw::loop_::Timeout::Finite(Duration::from_millis(100)))
            < 0
        {
            return Err("The PipeWire capture connection was interrupted.".into());
        }
        if let Ok(mut failure) = failure.lock()
            && let Some(message) = failure.take()
        {
            return Err(message);
        }
        let now = Instant::now();
        if first_frame.timed_out(
            now,
            shared.frame_ticket(generation).is_some(),
            shared.frame(now).is_some(),
        ) {
            return Err("The selected source did not provide a readable screen frame. Check the desktop portal and PipeWire, then choose a screen again.".into());
        }
    }
    let _ = stream.disconnect();
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn frame_images() -> Option<FrameImages> {
        Some((
            RgbImage::from_pixel(384, 216, Rgb([70, 120, 90])),
            [None, None, None, None],
        ))
    }

    #[test]
    fn inactive_portal_session_skips_pixel_copy_and_keeps_source_authorization() {
        let mut capture = WaylandCapture::default();
        let generation = {
            let mut state = capture.shared.0.lock().unwrap();
            let generation = state.begin();
            state.status.pending = false;
            state.status.active = true;
            state.status.restore_token = Some("retained portal authorization".into());
            generation
        };
        let now = Instant::now();
        let old = capture.shared.frame_ticket(generation).unwrap();
        assert!(
            capture
                .shared
                .copy_frame(old, now, "Shared game window", frame_images)
        );
        let original = capture.frame().unwrap();
        let retained = Arc::downgrade(&original.image);
        drop(original);
        capture.set_session_active(false);
        assert!(capture.selected());
        assert!(capture.status().active);
        assert_eq!(capture.status().issue, CaptureIssue::SessionInactive);
        assert_eq!(
            capture.status().restore_token.as_deref(),
            Some("retained portal authorization")
        );
        assert_eq!(capture.shared.0.lock().unwrap().generation, generation);
        assert!(retained.upgrade().is_none());
        assert!(capture.frame().is_none());
        assert!(capture.shared.frame_ticket(generation).is_none());
        assert!(
            !capture
                .shared
                .copy_frame(old, now, "Shared game window", || {
                    panic!("paused capture must not read or copy pixels")
                })
        );
        capture.set_session_active(true);
        assert!(capture.selected());
        assert!(capture.frame().is_none());
        assert_eq!(capture.status().issue, CaptureIssue::NoRecentFrame);
        let fresh = capture.shared.frame_ticket(generation).unwrap();
        assert_ne!(old, fresh);
        assert!(capture.shared.copy_frame(
            fresh,
            Instant::now(),
            "Shared game window",
            frame_images
        ));
        assert!(capture.frame().is_some());
    }

    #[test]
    fn in_flight_portal_copy_cannot_cross_a_pause_resume_generation() {
        let shared = Shared::default();
        let generation = {
            let mut state = shared.0.lock().unwrap();
            let generation = state.begin();
            state.status.active = true;
            state.status.pending = false;
            generation
        };
        let old = shared.frame_ticket(generation).unwrap();
        assert!(
            !shared.copy_frame(old, Instant::now(), "Shared game window", || {
                let images = frame_images();
                let mut state = shared.0.lock().unwrap();
                state.set_session_active(false);
                state.set_session_active(true);
                images
            })
        );
        assert!(shared.frame(Instant::now()).is_none());
        let fresh = shared.frame_ticket(generation).unwrap();
        assert!(shared.copy_frame(fresh, Instant::now(), "Shared game window", frame_images));
        let sequence = shared.frame(Instant::now()).unwrap().sequence;
        assert!(
            !shared.copy_frame(old, Instant::now(), "Shared game window", || {
                panic!("an old epoch cannot copy over the resumed frame")
            })
        );
        assert_eq!(shared.frame(Instant::now()).unwrap().sequence, sequence);
    }

    #[test]
    fn first_frame_timeout_does_not_expire_while_the_session_is_paused() {
        let now = Instant::now();
        let mut wait = FirstFrameWait::default();
        assert!(!wait.timed_out(now, true, false));
        assert!(!wait.timed_out(now + SERVICE_TIMEOUT / 2, false, false));
        let resumed = now + Duration::from_secs(3_600);
        assert!(!wait.timed_out(resumed, false, false));
        assert!(!wait.timed_out(resumed, true, false));
        assert!(!wait.timed_out(resumed + SERVICE_TIMEOUT / 2, true, false));
        assert!(wait.timed_out(resumed + SERVICE_TIMEOUT, true, false));
        assert!(!wait.timed_out(resumed + SERVICE_TIMEOUT, true, true));
        assert!(!wait.timed_out(resumed + Duration::from_secs(3_600), true, false));
    }

    #[test]
    fn sensor_session_gate_keeps_portal_selection_but_requires_a_new_frame() {
        use super::super::{GameSensor, TargetMode};
        let mut sensor = GameSensor::default();
        let generation = {
            let mut state = sensor.wayland.shared.0.lock().unwrap();
            let generation = state.begin();
            state.status.pending = false;
            state.status.active = true;
            generation
        };
        let ticket = sensor.wayland.shared.frame_ticket(generation).unwrap();
        assert!(sensor.wayland.shared.copy_frame(
            ticket,
            Instant::now(),
            "Shared game window",
            frame_images
        ));
        assert!(
            sensor
                .poll(true, TargetMode::Automatic, &[], false)
                .is_some()
        );
        sensor.set_session_active(false);
        assert!(sensor.screen_share_status().active);
        assert!(sensor.wayland.frame().is_none());
        assert!(sensor.sampled_window().is_none());
        assert!(
            sensor
                .poll(true, TargetMode::Automatic, &[], false)
                .is_none()
        );
        sensor.set_session_active(true);
        assert!(
            sensor
                .poll(true, TargetMode::Automatic, &[], false)
                .is_none()
        );
        assert_eq!(sensor.capture_state(), crate::scenes::CaptureState::Missing);
        let fresh = sensor.wayland.shared.frame_ticket(generation).unwrap();
        assert!(sensor.wayland.shared.copy_frame(
            fresh,
            Instant::now(),
            "Shared game window",
            frame_images
        ));
        sensor.last_poll = None;
        assert!(
            sensor
                .poll(true, TargetMode::Automatic, &[], false)
                .is_some()
        );
        assert_eq!(sensor.capture_state(), crate::scenes::CaptureState::Fresh);
    }

    #[test]
    fn strided_bgr_buffer_preserves_channels_and_skips_padding() {
        let bytes = [
            99, 99, 30, 20, 10, 60, 50, 40, 222, 222, 90, 80, 70, 120, 110, 100,
        ];
        let format = PixelFormat::from_spa(spa::param::video::VideoFormat::BGR).unwrap();
        let image = preview(&bytes, 2, 14, 8, 2, 2, format).unwrap();
        assert_eq!(*image.get_pixel(0, 0), Rgb([10, 20, 30]));
        assert_eq!(*image.get_pixel(image.width() - 1, 0), Rgb([40, 50, 60]));
        assert_eq!(*image.get_pixel(0, image.height() - 1), Rgb([70, 80, 90]));
        assert_eq!(
            *image.get_pixel(image.width() - 1, image.height() - 1),
            Rgb([100, 110, 120])
        );
    }

    #[test]
    fn all_advertised_rgb_formats_ignore_alpha_and_padding() {
        use spa::param::video::VideoFormat as F;
        for (format, bytes) in [
            (F::RGB, vec![10, 20, 30]),
            (F::BGR, vec![30, 20, 10]),
            (F::RGBx, vec![10, 20, 30, 255]),
            (F::RGBA, vec![10, 20, 30, 255]),
            (F::BGRx, vec![30, 20, 10, 255]),
            (F::BGRA, vec![30, 20, 10, 255]),
            (F::xRGB, vec![255, 10, 20, 30]),
            (F::ARGB, vec![255, 10, 20, 30]),
            (F::xBGR, vec![255, 30, 20, 10]),
            (F::ABGR, vec![255, 30, 20, 10]),
        ] {
            // Four native pixels exercise format conversion without upscaling
            // or weakening the unavailable-surface visibility threshold.
            let bytes = bytes.repeat(4);
            let image = preview(
                &bytes,
                0,
                bytes.len(),
                0,
                2,
                2,
                PixelFormat::from_spa(format).unwrap(),
            )
            .unwrap();
            assert_eq!(image.dimensions(), (2, 2));
            assert!(image.pixels().all(|pixel| *pixel == Rgb([10, 20, 30])));
        }
        assert!(PixelFormat::from_spa(F::NV12).is_none());
    }

    #[test]
    fn invalid_sizes_strides_and_blank_frames_are_rejected() {
        let bytes = vec![90; 24];
        let format = PixelFormat::from_spa(spa::param::video::VideoFormat::RGB).unwrap();
        assert!(preview(&bytes, 0, 24, 6, 2, 2, format).is_some());
        for (offset, size, stride, width, height) in [
            (0, 3, 3, 1, 1),
            (0, 11, 6, 2, 2),
            (20, 12, 6, 2, 2),
            (0, 24, 5, 2, 2),
            (0, 24, -6, 2, 2),
            (0, 24, 6, 0, 2),
            (0, 24, i32::MAX, 2, 2),
            (0, 24, 6, MAX_DIMENSION + 1, 2),
        ] {
            assert!(preview(&bytes, offset, size, stride, width, height, format).is_none());
        }
        assert!(preview(&[0; 24], 0, 24, 6, 2, 2, format).is_none());
    }

    #[test]
    fn preview_storage_stays_bounded_for_large_sources() {
        let width = 3_840;
        let height = 2_160;
        let bytes = vec![64; width * height * 4];
        let format = PixelFormat::from_spa(spa::param::video::VideoFormat::BGRx).unwrap();
        let image = preview(
            &bytes,
            0,
            bytes.len(),
            (width * 4) as i32,
            width as u32,
            height as u32,
            format,
        )
        .unwrap();
        assert_eq!(image.dimensions(), (1280, 720));
        assert!(image.len() <= 1280 * 720 * 3);
    }

    #[test]
    fn focused_previews_use_native_pixels_and_keep_their_screen_coordinates() {
        let original = RgbImage::from_fn(640, 360, |x, y| Rgb([(x / 3) as u8, (y / 2) as u8, 90]));
        let format = PixelFormat::from_spa(spa::param::video::VideoFormat::RGB).unwrap();
        for region in [
            TextRegion::QueueBottom,
            TextRegion::QueueTop,
            TextRegion::QueueCenter,
        ] {
            let image = preview_region(
                original.as_raw(),
                0,
                original.len(),
                640 * 3,
                [640, 360],
                format,
                region,
            )
            .unwrap();
            let ([left, top, width, height], expected) = text_sample_geometry(640, 360, region);
            assert_eq!(image.dimensions(), (expected[0].into(), expected[1].into()));
            assert_eq!(image.get_pixel(0, 0), original.get_pixel(left, top));
            assert_eq!(
                image.get_pixel(image.width() - 1, image.height() - 1),
                original.get_pixel(left + width - 1, top + height - 1)
            );
        }
    }

    #[test]
    fn stop_and_new_selection_reject_late_worker_frames() {
        let mut capture = WaylandCapture::default();
        let old = capture.shared.0.lock().unwrap().begin();
        capture.stop();
        capture
            .shared
            .change(old, |state| state.status.active = true);
        assert!(!capture.status().active);
        let current = capture.shared.0.lock().unwrap().begin();
        capture
            .shared
            .change(old, |state| state.status.pending = false);
        assert!(capture.status().pending);
        capture
            .shared
            .change(current, |state| state.status.pending = false);
        assert!(!capture.status().pending);
    }

    #[test]
    fn restore_tokens_rotate_and_revocation_clears_them() {
        let mut state = State::default();
        state.status.restore_token = Some("old token".into());
        state.begin();
        assert_eq!(state.status.restore_token, None);
        assert_eq!(state.status.token_revision, 1);
        state.status.restore_token = Some("replacement".into());
        state.finish("Stopped".into(), false);
        assert_eq!(state.status.restore_token.as_deref(), Some("replacement"));
        state.finish("Revoked".into(), true);
        assert_eq!(state.status.restore_token, None);
        assert_eq!(state.status.token_revision, 2);
    }

    #[test]
    fn paused_and_stale_frames_never_reach_game_sync() {
        let shared = Shared::default();
        let now = Instant::now();
        {
            let mut state = shared.0.lock().unwrap();
            state.status.active = true;
            state.frame = Some(SharedFrame {
                image: Arc::new(RgbImage::new(2, 2)),
                queue_images: [None, None, None, None],
                sequence: 1,
                generation: 1,
                label: "Shared screen",
                captured: now,
            });
        }
        assert!(shared.frame(now + Duration::from_millis(200)).is_some());
        assert!(shared.frame(now + FRESH_FRAME).is_none());
        shared.0.lock().unwrap().status.active = false;
        assert!(shared.frame(now).is_none());
    }

    #[test]
    fn selected_portal_frame_drives_existing_sensor_and_survives_disable() {
        use super::super::{GameSensor, SHARED_WINDOW, TargetMode};
        let mut sensor = GameSensor::default();
        sensor.set_visual_sampling(true);
        // Expiration is tested with injected times separately. Keep this
        // integration frame fresh while other unit tests share the CPU.
        let captured = Instant::now() - Duration::from_millis(100);
        {
            let mut state = sensor.wayland.shared.0.lock().unwrap();
            state.status.active = true;
            state.status.restore_token = Some("next session".into());
            state.frame = Some(SharedFrame {
                image: Arc::new(RgbImage::from_pixel(384, 216, Rgb([70, 120, 90]))),
                queue_images: [None, None, None, None],
                sequence: 1,
                generation: 1,
                label: "Shared game window",
                captured,
            });
        }
        assert!(sensor.start_context(TargetMode::Automatic, &[]).is_some());
        assert!(sensor.start_context(TargetMode::Automatic, &[]).is_some());
        assert_eq!(sensor.capture_diagnostics().visual_attempts, 1);
        assert_eq!(sensor.capture_diagnostics().visual_frames, 1);
        assert!(
            sensor
                .poll(true, TargetMode::Automatic, &[], false)
                .is_some()
        );
        assert!(sensor.on_target());
        assert_eq!(
            sensor.capture_status().mode,
            super::super::CaptureMode::ExplicitShared
        );
        assert!(!sensor.capture_status().foreground_known);
        assert_eq!(sensor.capture_status().issue, CaptureIssue::None);
        assert_eq!(sensor.context_process_id(), None);
        assert_eq!(sensor.sampled_window(), Some(SHARED_WINDOW));
        assert_eq!(sensor.executable(), Some("desktop-portal"));
        assert_eq!(sensor.display_name(), Some("Shared game window"));
        assert_eq!(
            sensor.foreground_title().as_deref(),
            Some("Shared game window")
        );
        assert_eq!(
            sensor.take_visual_sample().unwrap().dimensions(),
            (
                crate::auto_cues::SAMPLE_WIDTH,
                crate::auto_cues::SAMPLE_HEIGHT
            )
        );
        assert!(sensor.take_visual_sample().is_none());
        assert_eq!(sensor.capture_diagnostics().visual_attempts, 1);
        assert_eq!(sensor.capture_diagnostics().visual_frames, 1);
        sensor.last_poll = None;
        assert!(
            sensor
                .poll(true, TargetMode::Automatic, &[], false)
                .is_some()
        );
        assert_eq!(
            sensor.capture_state(),
            crate::scenes::CaptureState::Throttled
        );
        assert_eq!(sensor.capture_diagnostics().visual_attempts, 1);
        assert_eq!(sensor.capture_diagnostics().visual_frames, 1);
        let super::super::TextCapture::Frame(text) = sensor.capture_text_region(TextRegion::Full)
        else {
            panic!("the selected shared frame should be captured")
        };
        assert_eq!(text.image.dimensions(), (384, 216));
        assert_eq!(text.captured, captured);
        assert_eq!(text.viewport, [0, 0, 1_000, 1_000]);
        assert!(sensor.capture_text_sample().is_none());
        assert_eq!(sensor.capture_diagnostics().text_attempts, 1);
        assert_eq!(sensor.capture_diagnostics().text_frames, 1);
        assert!(sensor.capture_diagnostics().last_text_age_ms.unwrap() >= 100);
        assert!(
            sensor
                .poll(false, TargetMode::Automatic, &[], false)
                .is_none()
        );
        assert_eq!(sensor.capture_diagnostics().polls, 3);
        assert_eq!(sensor.capture_diagnostics().visual_frames, 1);
        assert_eq!(sensor.capture_diagnostics().text_frames, 1);
        assert!(sensor.screen_share_status().active);
        assert!(
            sensor
                .poll(true, TargetMode::Automatic, &[], false)
                .is_some()
        );
        assert_eq!(sensor.capture_state(), crate::scenes::CaptureState::Fresh);
        assert_eq!(sensor.capture_diagnostics().polls, 4);
        assert_eq!(sensor.capture_diagnostics().visual_attempts, 1);
        assert_eq!(sensor.capture_diagnostics().visual_frames, 1);
        assert_eq!(
            sensor.screen_share_status().restore_token.as_deref(),
            Some("next session")
        );
        sensor.stop_screen_share();
        assert!(!sensor.screen_share_status().active);
        assert!(sensor.sampled_window().is_none());
    }

    #[test]
    fn fresh_unchanged_shared_pixels_are_not_a_frozen_or_idle_signal() {
        use super::super::{CaptureMode, GameSensor, TargetMode};
        let mut sensor = GameSensor::default();
        let pixels = Arc::new(RgbImage::from_pixel(384, 216, Rgb([70, 120, 90])));
        for sequence in 1..=3 {
            {
                let mut state = sensor.wayland.shared.0.lock().unwrap();
                state.status.active = true;
                state.frame = Some(SharedFrame {
                    image: pixels.clone(),
                    queue_images: [None, None, None, None],
                    sequence,
                    generation: 1,
                    label: "Shared game window",
                    captured: Instant::now(),
                });
            }
            sensor.last_poll = None;
            assert!(
                sensor
                    .poll(true, TargetMode::Automatic, &[], false)
                    .is_some()
            );
            assert_eq!(sensor.capture_state(), crate::scenes::CaptureState::Fresh);
            assert_eq!(sensor.capture_status().mode, CaptureMode::ExplicitShared);
            assert_eq!(sensor.capture_status().issue, CaptureIssue::None);
            assert!(!sensor.capture_status().foreground_known);
            assert_eq!(sensor.capture_diagnostics().visual_frames, sequence);
        }
        {
            let mut state = sensor.wayland.shared.0.lock().unwrap();
            state.frame.as_mut().unwrap().captured = Instant::now() - FRESH_FRAME;
        }
        sensor.last_poll = None;
        assert!(
            sensor
                .poll(true, TargetMode::Automatic, &[], false)
                .is_none()
        );
        assert_eq!(sensor.capture_state(), crate::scenes::CaptureState::Missing);
        assert_eq!(sensor.capture_status().issue, CaptureIssue::NoRecentFrame);
        assert_eq!(sensor.capture_diagnostics().polls, 4);
        assert_eq!(sensor.capture_diagnostics().visual_attempts, 3);
        assert_eq!(sensor.capture_diagnostics().visual_frames, 3);
        assert!(
            sensor
                .capture_status()
                .detail()
                .contains("does not establish")
        );
    }

    #[test]
    fn cancellation_interrupts_pending_portal_operation() {
        let (sender, receiver) = async_channel::bounded(1);
        sender.try_send(()).unwrap();
        let result: Result<(), String> =
            future::block_on(bounded(future::pending(), &receiver, SERVICE_TIMEOUT));
        assert_eq!(result, Err("Screen sharing stopped.".into()));
    }

    #[test]
    fn negotiated_video_and_memory_descriptions_are_valid_pods() {
        let video = video_params().unwrap();
        assert!(spa::pod::Pod::from_bytes(&video).is_some());
        let memory = mapped_buffer_params().unwrap();
        assert!(spa::pod::Pod::from_bytes(&memory).is_some());
    }

    #[test]
    fn permission_cancellation_has_an_actionable_status() {
        let error = portal_error(ashpd::Error::Response(ResponseError::Cancelled));
        assert!(error.contains("cancelled or denied"));
        assert!(error.contains("Choose a screen"));
        let denied = portal_error(ashpd::Error::Portal(ashpd::PortalError::NotAllowed(
            "Denied".into(),
        )));
        assert!(denied.contains("desktop denied screen sharing"));
        assert!(denied.contains("privacy settings"));
    }
}
