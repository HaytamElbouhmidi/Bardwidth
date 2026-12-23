//! Bardwidth v0.23.0 | Linux session hints, controller-aware idle and scoped output peaks.

mod pulse;

use super::{AudioOutput, AudioScope, Snapshot};
use futures_lite::{StreamExt, future};
use std::cell::Cell;
use std::collections::HashMap;
use std::future::Future;
use std::io;
use std::os::unix::net::UnixStream;
use std::path::PathBuf;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};
use x11rb::connection::Connection as XConnection;
use x11rb::protocol::screensaver::ConnectionExt;
use x11rb::reexports::x11rb_protocol::{parse_display, xauth};
use x11rb::rust_connection::{DefaultStream, PollMode, RustConnection, Stream};
use x11rb::utils::RawFdContainer;
use zbus::proxy::SignalStream;
use zbus::zvariant::{OwnedObjectPath, OwnedValue};
use zbus::{Connection, Proxy};

const CALL_TIMEOUT: Duration = Duration::from_millis(350);
const CONNECT_RETRY: Duration = Duration::from_secs(10);

fn bounded<T>(future: impl Future<Output = T>) -> Option<T> {
    future::block_on(future::race(async { Some(future.await) }, async {
        async_io::Timer::after(CALL_TIMEOUT).await;
        None
    }))
}

struct DeadlineStream {
    inner: DefaultStream,
    deadline: Cell<Instant>,
}

impl Stream for DeadlineStream {
    fn poll(&self, _: PollMode) -> io::Result<()> {
        if Instant::now() >= self.deadline.get() {
            return Err(io::Error::new(
                io::ErrorKind::TimedOut,
                "X11 idle query timed out",
            ));
        }
        // Reads and writes below are nonblocking. A short retry keeps the deadline bounded.
        std::thread::sleep(Duration::from_millis(1));
        Ok(())
    }

    fn read(&self, bytes: &mut [u8], descriptors: &mut Vec<RawFdContainer>) -> io::Result<usize> {
        self.inner.read(bytes, descriptors)
    }

    fn write(&self, bytes: &[u8], descriptors: &mut Vec<RawFdContainer>) -> io::Result<usize> {
        self.inner.write(bytes, descriptors)
    }
}

fn x11_idle_connection() -> Option<(RustConnection<DeadlineStream>, u32)> {
    let display = parse_display::parse_display(None).ok()?;
    for address in display.connect_instruction() {
        let parse_display::ConnectAddress::Socket(path) = address else {
            continue;
        };
        let Some(Ok(stream)) = bounded(async_io::Async::<UnixStream>::connect(path)) else {
            continue;
        };
        let (inner, (family, address)) =
            DefaultStream::from_unix_stream(stream.into_inner().ok()?).ok()?;
        let (name, data) = xauth::get_auth(family, &address, display.display)
            .ok()
            .flatten()
            .unwrap_or_default();
        let stream = DeadlineStream {
            inner,
            deadline: Cell::new(Instant::now() + CALL_TIMEOUT),
        };
        let connection = RustConnection::connect_to_stream_with_auth_info(
            stream,
            display.screen.into(),
            name,
            data,
        )
        .ok()?;
        let root = connection.setup().roots[usize::from(display.screen)].root;
        return Some((connection, root));
    }
    None
}

struct LoginSession {
    connection: Connection,
    path: OwnedObjectPath,
    sleep_events: SignalStream<'static>,
}

#[derive(Default)]
struct SleepState {
    confirmed: Option<bool>,
    suspend_generation: u64,
    resume_generation: u64,
}

impl SleepState {
    fn observe(&mut self, suspended: bool) {
        if self.confirmed != Some(suspended) {
            if suspended {
                self.suspend_generation = self.suspend_generation.wrapping_add(1);
            } else if self.confirmed == Some(true) {
                self.resume_generation = self.resume_generation.wrapping_add(1);
            }
        }
        self.confirmed = Some(suspended);
    }
}

impl LoginSession {
    fn connect() -> Option<Self> {
        bounded(async {
            let connection = zbus::connection::Builder::system()
                .ok()?
                .method_timeout(CALL_TIMEOUT)
                .build()
                .await
                .ok()?;
            let manager = Proxy::new_owned(
                connection.clone(),
                "org.freedesktop.login1",
                "/org/freedesktop/login1",
                "org.freedesktop.login1.Manager",
            )
            .await
            .ok()?;
            let path: OwnedObjectPath = manager
                .call("GetSessionByPID", &(std::process::id(),))
                .await
                .ok()?;
            let sleep_events = manager.receive_signal("PrepareForSleep").await.ok()?;
            Some(Self {
                connection,
                path,
                sleep_events,
            })
        })
        .flatten()
    }

    fn properties(&self) -> Option<HashMap<String, OwnedValue>> {
        bounded(async {
            let proxy = Proxy::new(
                &self.connection,
                "org.freedesktop.login1",
                self.path.as_str(),
                "org.freedesktop.DBus.Properties",
            )
            .await
            .ok()?;
            proxy
                .call("GetAll", &("org.freedesktop.login1.Session",))
                .await
                .ok()
        })
        .flatten()
    }

    fn sleep_state(&self) -> Option<bool> {
        bounded(async {
            let manager = Proxy::new(
                &self.connection,
                "org.freedesktop.login1",
                "/org/freedesktop/login1",
                "org.freedesktop.login1.Manager",
            )
            .await
            .ok()?;
            manager.get_property("PreparingForSleep").await.ok()
        })
        .flatten()
    }

    fn read_sleep_events(&mut self, sleep: &mut SleepState) -> bool {
        let mut observed = false;
        for _ in 0..64 {
            let Some(Some(message)) = future::block_on(future::poll_once(self.sleep_events.next()))
            else {
                break;
            };
            if let Ok((sleeping,)) = message.body().deserialize::<(bool,)>() {
                sleep.observe(sleeping);
                observed = true;
            }
        }
        observed
    }
}

pub(super) struct Native {
    login: Option<LoginSession>,
    x11: Option<(RustConnection<DeadlineStream>, u32)>,
    last_connect: Option<Instant>,
    audio: pulse::Observer,
    sleep: SleepState,
}

impl Native {
    pub(super) fn new() -> Self {
        Self {
            login: None,
            x11: None,
            last_connect: None,
            audio: pulse::Observer::new(),
            sleep: SleepState::default(),
        }
    }

    fn connect(&mut self) {
        if self
            .last_connect
            .is_some_and(|last| last.elapsed() < CONNECT_RETRY)
        {
            return;
        }
        self.last_connect = Some(Instant::now());
        if self.login.is_none() {
            self.login = LoginSession::connect();
        }
        // XWayland input does not represent all native Wayland input.
        if self.x11.is_none() && std::env::var_os("WAYLAND_DISPLAY").is_none() {
            self.x11 = x11_idle_connection();
        }
    }

    pub(super) fn poll(&mut self) -> Snapshot {
        self.connect();
        let mut snapshot = Snapshot::default();
        if let Some(login) = &mut self.login {
            let mut sleep_observed = login.read_sleep_events(&mut self.sleep);
            let properties = login.properties();
            if let Some(suspended) = login.sleep_state() {
                self.sleep.observe(suspended);
                sleep_observed = true;
            }
            if sleep_observed {
                snapshot.suspended = self.sleep.confirmed;
            }
            if let Some(properties) = properties {
                snapshot.locked = properties
                    .get("LockedHint")
                    .and_then(|value| bool::try_from(value).ok());
                snapshot.idle_seconds = idle_hint(&properties, SystemTime::now());
            } else {
                self.login = None;
            }
        }
        snapshot.suspend_generation = self.sleep.suspend_generation;
        snapshot.resume_generation = self.sleep.resume_generation;
        if let Some((connection, root)) = &self.x11 {
            connection
                .stream()
                .deadline
                .set(Instant::now() + CALL_TIMEOUT);
            let idle = connection
                .screensaver_query_info(*root)
                .ok()
                .and_then(|cookie| cookie.reply().ok());
            if let Some(idle) = idle {
                snapshot.idle_seconds = Some(u64::from(idle.ms_since_user_input) / 1000);
            } else {
                self.x11 = None;
            }
        }
        let (audible, communications, audio_status) = self.audio.poll();
        snapshot.other_audio_active = audible;
        snapshot.communications_active = communications;
        snapshot.status = format!(
            "{audio_status} {}",
            if snapshot.locked.is_some() {
                "Session state comes from logind. Idle age uses X11 input or the desktop idle hint."
            } else {
                "Desktop lock state is unavailable."
            }
        );
        snapshot
    }

    pub(super) fn configure(
        &mut self,
        process: Option<u32>,
        roots: &[PathBuf],
        scope: AudioScope,
        output: &AudioOutput,
    ) {
        self.audio.configure(process, roots, scope, output);
    }

    pub(super) fn game_level(&mut self) -> Option<f32> {
        self.audio.game_level()
    }
}

fn idle_hint(properties: &HashMap<String, OwnedValue>, now: SystemTime) -> Option<u64> {
    let idle = bool::try_from(properties.get("IdleHint")?).ok()?;
    let since = u64::try_from(properties.get("IdleSinceHint")?).ok()?;
    if since == 0 {
        return None;
    }
    if !idle {
        return Some(0);
    }
    let current = now.duration_since(UNIX_EPOCH).ok()?.as_micros();
    if u128::from(since) > current {
        return None;
    }
    u64::try_from((current - u128::from(since)) / 1_000_000).ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn absent_or_future_idle_hint_is_unknown() {
        let now = UNIX_EPOCH + Duration::from_secs(100);
        let mut properties = HashMap::from([
            ("IdleHint".into(), OwnedValue::from(true)),
            ("IdleSinceHint".into(), OwnedValue::from(0_u64)),
        ]);
        assert_eq!(idle_hint(&properties, now), None);
        properties.insert("IdleSinceHint".into(), OwnedValue::from(101_000_000_u64));
        assert_eq!(idle_hint(&properties, now), None);
        properties.insert("IdleSinceHint".into(), OwnedValue::from(90_000_000_u64));
        assert_eq!(idle_hint(&properties, now), Some(10));
        properties.insert("IdleHint".into(), OwnedValue::from(false));
        assert_eq!(idle_hint(&properties, now), Some(0));
    }

    #[test]
    fn a_current_logind_state_recovers_a_missed_resume_without_replaying_it() {
        let mut sleep = SleepState::default();
        sleep.observe(false);
        assert_eq!(sleep.resume_generation, 0);
        sleep.observe(true);
        assert_eq!(sleep.suspend_generation, 1);
        // A fresh PreparingForSleep property can reconcile a lost resume signal.
        sleep.observe(false);
        assert_eq!(sleep.confirmed, Some(false));
        assert_eq!(sleep.resume_generation, 1);
        // A delayed copy of that same signal must not create a second resume event.
        sleep.observe(false);
        assert_eq!(sleep.resume_generation, 1);
        sleep.observe(true);
        sleep.observe(false);
        assert_eq!(sleep.resume_generation, 2);
    }
}
