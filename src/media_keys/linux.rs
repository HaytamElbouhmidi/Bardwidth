//! Bardwidth v0.22.0 | The MPRIS player interface used by Linux desktops, headsets and SteamOS.

use super::{Button, Playback, Status, command};
use crate::engine::Command;
use std::{
    collections::HashMap,
    sync::{
        Arc, Mutex,
        mpsc::{Receiver, Sender},
    },
    time::Instant,
};
use zbus::{
    block_on, interface,
    object_server::SignalEmitter,
    zvariant::{ObjectPath, OwnedValue, Str, Value},
};

const NAME: &str = "org.mpris.MediaPlayer2.bardwidth";
const PATH: &str = "/org/mpris/MediaPlayer2";

struct Shared {
    status: Status,
    since: Instant,
}

impl Shared {
    fn position(&self) -> f32 {
        let moving = if self.status.playback == Playback::Playing {
            self.since.elapsed().as_secs_f32()
        } else {
            0.0
        };
        let end = self.status.song.as_ref().map_or(0.0, |song| song.seconds);
        (self.status.elapsed + moving).min(if end > 0.0 { end } else { f32::MAX })
    }
}

struct Root;

#[interface(name = "org.mpris.MediaPlayer2")]
impl Root {
    fn raise(&self) {}

    fn quit(&self) {}

    #[zbus(property)]
    fn can_quit(&self) -> bool {
        false
    }

    #[zbus(property)]
    fn can_raise(&self) -> bool {
        false
    }

    #[zbus(property)]
    fn has_track_list(&self) -> bool {
        false
    }

    #[zbus(property)]
    fn identity(&self) -> &str {
        "Bardwidth"
    }

    #[zbus(property)]
    fn desktop_entry(&self) -> &str {
        // The portable installation uses its own entry, so it can sit beside a package.
        let portable = std::env::var_os("XDG_DATA_HOME")
            .map(std::path::PathBuf::from)
            .or_else(|| {
                std::env::var_os("HOME")
                    .map(|home| std::path::PathBuf::from(home).join(".local/share"))
            })
            .is_some_and(|data| {
                data.join("applications/bardwidth-portable.desktop")
                    .is_file()
            });
        if portable {
            "bardwidth-portable"
        } else {
            "bardwidth"
        }
    }

    #[zbus(property)]
    fn supported_uri_schemes(&self) -> Vec<String> {
        Vec::new()
    }

    #[zbus(property)]
    fn supported_mime_types(&self) -> Vec<String> {
        Vec::new()
    }
}

struct Player {
    commands: Sender<Command>,
    shared: Arc<Mutex<Shared>>,
}

impl Player {
    fn read<T>(&self, read: impl FnOnce(&Shared) -> T) -> T {
        read(
            &self
                .shared
                .lock()
                .unwrap_or_else(|error| error.into_inner()),
        )
    }

    fn press(&self, button: Button) {
        let playback = self.read(|shared| shared.status.playback);
        if let Some(command) = command(button, playback) {
            let _ = self.commands.send(command);
        }
    }

    fn seek_to(&self, seconds: f32) {
        if self.read(|shared| shared.status.seekable) {
            let _ = self.commands.send(Command::Seek(seconds.max(0.0)));
        }
    }
}

/// Desktops only need to tell songs apart. A song ID can contain a file location, so it is hashed.
fn track_path(id: &str) -> ObjectPath<'static> {
    let code = blake3::hash(id.as_bytes()).to_hex();
    ObjectPath::try_from(format!("/org/bardwidth/song/s{}", &code[..32]))
        .unwrap_or_else(|_| ObjectPath::from_static_str_unchecked("/org/bardwidth/song/none"))
}

fn micros(seconds: f32) -> i64 {
    (f64::from(seconds) * 1_000_000.0) as i64
}

#[interface(name = "org.mpris.MediaPlayer2.Player")]
impl Player {
    fn next(&self) {
        self.press(Button::Next);
    }

    fn previous(&self) {
        self.press(Button::Previous);
    }

    fn pause(&self) {
        self.press(Button::Pause);
    }

    fn play_pause(&self) {
        self.press(Button::Toggle);
    }

    fn stop(&self) {
        self.press(Button::Stop);
    }

    fn play(&self) {
        self.press(Button::Play);
    }

    fn seek(&self, offset: i64) {
        let position = self.read(Shared::position);
        self.seek_to(position + (offset as f64 / 1_000_000.0) as f32);
    }

    fn set_position(&self, track: ObjectPath<'_>, position: i64) {
        // A late request for the previous song must not move this one.
        let current = self.read(|shared| {
            shared
                .status
                .song
                .as_ref()
                .is_some_and(|song| track_path(&song.id) == track)
        });
        if current && position >= 0 {
            self.seek_to((position as f64 / 1_000_000.0) as f32);
        }
    }

    fn open_uri(&self, _uri: &str) -> zbus::fdo::Result<()> {
        Err(zbus::fdo::Error::NotSupported(
            "Add links from Bardwidth.".into(),
        ))
    }

    #[zbus(signal)]
    async fn seeked(emitter: &SignalEmitter<'_>, position: i64) -> zbus::Result<()>;

    #[zbus(property)]
    fn playback_status(&self) -> &str {
        self.read(|shared| match shared.status.playback {
            Playback::Stopped => "Stopped",
            Playback::Playing => "Playing",
            Playback::Paused => "Paused",
        })
    }

    #[zbus(property)]
    fn rate(&self) -> f64 {
        1.0
    }

    #[zbus(property)]
    fn minimum_rate(&self) -> f64 {
        1.0
    }

    #[zbus(property)]
    fn maximum_rate(&self) -> f64 {
        1.0
    }

    #[zbus(property)]
    fn metadata(&self) -> HashMap<String, OwnedValue> {
        self.read(|shared| {
            let mut fields: HashMap<String, OwnedValue> = HashMap::new();
            let Some(song) = &shared.status.song else {
                return fields;
            };
            let mut add = |name: &str, value: Value<'_>| {
                if let Ok(value) = value.try_to_owned() {
                    fields.insert(name.into(), value);
                }
            };
            add("mpris:trackid", Value::from(track_path(&song.id)));
            if song.seconds > 0.0 {
                add("mpris:length", Value::from(micros(song.seconds)));
            }
            add("xesam:title", Value::from(Str::from(song.title.as_str())));
            if !song.artist.is_empty() {
                add("xesam:artist", Value::from(vec![song.artist.as_str()]));
            }
            if !song.album.is_empty() {
                add("xesam:album", Value::from(Str::from(song.album.as_str())));
            }
            if let Some(artwork) = &song.artwork {
                add("mpris:artUrl", Value::from(Str::from(artwork.as_str())));
            }
            fields
        })
    }

    #[zbus(property)]
    fn volume(&self) -> f64 {
        self.read(|shared| f64::from(shared.status.volume))
    }

    #[zbus(property)]
    fn set_volume(&self, volume: f64) {
        if volume.is_finite() {
            let _ = self
                .commands
                .send(Command::Volume(volume.clamp(0.0, 1.0) as f32));
        }
    }

    #[zbus(property(emits_changed_signal = "false"))]
    fn position(&self) -> i64 {
        micros(self.read(Shared::position))
    }

    #[zbus(property)]
    fn can_go_next(&self) -> bool {
        true
    }

    #[zbus(property)]
    fn can_go_previous(&self) -> bool {
        self.read(|shared| shared.status.can_go_back || shared.status.song.is_some())
    }

    #[zbus(property)]
    fn can_play(&self) -> bool {
        true
    }

    #[zbus(property)]
    fn can_pause(&self) -> bool {
        true
    }

    #[zbus(property)]
    fn can_seek(&self) -> bool {
        self.read(|shared| shared.status.seekable)
    }

    #[zbus(property(emits_changed_signal = "const"))]
    fn can_control(&self) -> bool {
        true
    }
}

pub(super) fn run(commands: &Sender<Command>, updates: &Receiver<Status>) {
    if let Err(error) = serve(
        commands,
        updates,
        zbus::blocking::connection::Builder::session(),
    ) {
        // Desktops without a session bus still play music.
        let _ = error;
    }
}

fn serve(
    commands: &Sender<Command>,
    updates: &Receiver<Status>,
    builder: zbus::Result<zbus::blocking::connection::Builder<'_>>,
) -> zbus::Result<()> {
    let shared = Arc::new(Mutex::new(Shared {
        status: Status::default(),
        since: Instant::now(),
    }));
    let connection = builder?
        .serve_at(PATH, Root)?
        .serve_at(
            PATH,
            Player {
                commands: commands.clone(),
                shared: Arc::clone(&shared),
            },
        )?
        .name(NAME)?
        .build()?;
    let player = connection.object_server().interface::<_, Player>(PATH)?;
    while let Ok(mut status) = updates.recv() {
        // Only the newest state matters after a burst of changes.
        while let Ok(newer) = updates.try_recv() {
            status = newer;
        }
        let (previous, expected) = {
            let mut shared = shared.lock().unwrap_or_else(|error| error.into_inner());
            let expected = shared.position();
            let previous = std::mem::replace(&mut shared.status, status.clone());
            shared.since = Instant::now();
            (previous, expected)
        };
        let emitter = player.signal_emitter();
        let current = player.get();
        block_on(async {
            if previous.playback != status.playback {
                current.playback_status_changed(emitter).await?;
            }
            if previous.song != status.song {
                current.metadata_changed(emitter).await?;
            } else if (status.elapsed - expected).abs() > 1.5 {
                Player::seeked(emitter, micros(status.elapsed)).await?;
            }
            if previous.volume != status.volume {
                current.volume_changed(emitter).await?;
            }
            if previous.seekable != status.seekable {
                current.can_seek_changed(emitter).await?;
            }
            if (previous.can_go_back, previous.song.is_some())
                != (status.can_go_back, status.song.is_some())
            {
                current.can_go_previous_changed(emitter).await?;
            }
            zbus::Result::Ok(())
        })?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::media_keys::Song;
    use std::{sync::mpsc, time::Duration};

    #[test]
    fn song_paths_accept_every_id() {
        for id in ["yt:abcdefghijk", "/music/Song (live) – 1.flac", "", "音楽"] {
            let path = track_path(id);
            assert!(path.as_str().starts_with("/org/bardwidth/song/s"), "{path}");
            assert_eq!(path.as_str().len(), "/org/bardwidth/song/s".len() + 32);
        }
        assert_ne!(track_path("a"), track_path("b"));
    }

    /// Uses the same bus, name and calls as a desktop. Run it inside dbus-run-session.
    #[test]
    #[ignore = "Needs a private session bus from dbus-run-session"]
    fn a_desktop_can_read_the_song_and_press_every_button() {
        let (commands, pressed) = mpsc::channel();
        let (updates, receiver) = mpsc::channel();
        let worker = std::thread::spawn(move || run(&commands, &receiver));
        let playing = Status {
            song: Some(Song {
                id: "yt:sample00001".into(),
                title: "Example song".into(),
                artist: "Example artist".into(),
                seconds: 200.0,
                ..Song::default()
            }),
            playback: Playback::Playing,
            elapsed: 30.0,
            volume: 0.7,
            seekable: true,
            can_go_back: false,
        };
        updates.send(playing.clone()).unwrap();
        let client = zbus::blocking::Connection::session().unwrap();
        let player = |cache| {
            zbus::blocking::proxy::Builder::<zbus::blocking::Proxy>::new(&client)
                .destination(NAME)
                .unwrap()
                .path(PATH)
                .unwrap()
                .interface("org.mpris.MediaPlayer2.Player")
                .unwrap()
                .cache_properties(cache)
                .build()
                .unwrap()
        };
        let player = player(zbus::proxy::CacheProperties::No);
        let deadline = Instant::now() + Duration::from_secs(10);
        while !player
            .get_property::<String>("PlaybackStatus")
            .is_ok_and(|state| state == "Playing")
        {
            assert!(Instant::now() < deadline, "The player never appeared.");
            std::thread::sleep(Duration::from_millis(50));
        }
        let song: HashMap<String, OwnedValue> = player.get_property("Metadata").unwrap();
        assert_eq!(
            <&str>::try_from(&song["xesam:title"]).unwrap(),
            "Example song"
        );
        assert_eq!(i64::try_from(&song["mpris:length"]).unwrap(), 200_000_000);
        assert!(!song.contains_key("mpris:artUrl"));
        let position: i64 = player.get_property("Position").unwrap();
        assert!((30_000_000..45_000_000).contains(&position), "{position}");
        for (method, expected) in [
            ("PlayPause", "toggle"),
            ("Pause", "toggle"),
            ("Play", ""),
            ("Next", "next"),
            ("Previous", "previous"),
            ("Stop", "stop"),
        ] {
            player.call_method(method, &()).unwrap();
            let found = match pressed.recv_timeout(Duration::from_millis(200)) {
                Ok(Command::Toggle) => "toggle",
                Ok(Command::Next) => "next",
                Ok(Command::Previous) => "previous",
                Ok(Command::Stop) => "stop",
                Ok(_) => "other",
                Err(_) => "",
            };
            assert_eq!(found, expected, "{method}");
        }
        player.call_method("Seek", &(10_000_000_i64,)).unwrap();
        assert!(matches!(
            pressed.recv_timeout(Duration::from_secs(2)),
            Ok(Command::Seek(seconds)) if (40.0..60.0).contains(&seconds)
        ));
        let stale = track_path("yt:another0001");
        player
            .call_method("SetPosition", &(stale, 90_000_000_i64))
            .unwrap();
        assert!(pressed.recv_timeout(Duration::from_millis(100)).is_err());
        player.set_property("Volume", 0.25_f64).unwrap();
        assert!(matches!(
            pressed.recv_timeout(Duration::from_secs(2)),
            Ok(Command::Volume(volume)) if volume == 0.25
        ));
        // Desktops redraw only after a signal, so a pause has to announce itself.
        let properties = zbus::blocking::fdo::PropertiesProxy::builder(&client)
            .destination(NAME)
            .unwrap()
            .path(PATH)
            .unwrap()
            .build()
            .unwrap();
        let mut changes = properties.receive_properties_changed().unwrap();
        updates
            .send(Status {
                playback: Playback::Paused,
                ..playing
            })
            .unwrap();
        let announced = changes.next().is_some_and(|change| {
            change
                .args()
                .is_ok_and(|change| change.changed_properties.contains_key("PlaybackStatus"))
        });
        assert!(announced);
        drop(updates);
        worker.join().unwrap();
        assert!(
            player.get_property::<String>("PlaybackStatus").is_err(),
            "the player leaves the desktop when Bardwidth closes"
        );
    }
}
