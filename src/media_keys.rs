//! Bardwidth v0.22.0 | Media keys, headset buttons and the desktop's own player controls.
//!
//! Games keep the keyboard focus, so these controls work while Bardwidth is in the background.
//! Everything here is optional. A desktop without media controls changes nothing else.

use crate::engine::{Command, View};
use std::sync::mpsc::{self, Sender};

#[cfg(target_os = "linux")]
mod linux;
#[cfg(target_os = "linux")]
use linux as platform;
#[cfg(windows)]
mod windows;
#[cfg(windows)]
use windows as platform;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum Playback {
    #[default]
    Stopped,
    Playing,
    Paused,
}

/// What the desktop can show about the current song.
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct Song {
    id: String,
    title: String,
    artist: String,
    album: String,
    /// The same public thumbnail the player shows. Local covers stay inside Bardwidth.
    artwork: Option<String>,
    seconds: f32,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct Status {
    song: Option<Song>,
    playback: Playback,
    elapsed: f32,
    volume: f32,
    seekable: bool,
    can_go_back: bool,
}

impl Status {
    fn new(view: &View) -> Self {
        let song = view.track().map(|song| Song {
            id: song.id.clone(),
            title: song.title.clone(),
            artist: song.artist.clone(),
            album: song.album.clone(),
            artwork: song
                .video_id()
                .map(|id| format!("https://i.ytimg.com/vi/{id}/mqdefault.jpg")),
            seconds: view.length.max(0.0),
        });
        let paused = view.paused || view.away_paused || view.playback_response.paused();
        Self {
            playback: match (&song, paused) {
                (None, _) => Playback::Stopped,
                (Some(_), true) => Playback::Paused,
                (Some(_), false) => Playback::Playing,
            },
            song,
            elapsed: view.elapsed.max(0.0),
            volume: view.db.volume,
            seekable: view.seekable,
            can_go_back: view.can_go_back,
        }
    }

    /// Playing time moves by itself. Only a jump, such as a seek, is worth reporting.
    fn differs(&self, next: &Self, seconds: f32) -> bool {
        let expected = if self.playback == Playback::Playing {
            self.elapsed + seconds
        } else {
            self.elapsed
        };
        (next.elapsed - expected).abs() > 1.5
            || Self {
                elapsed: 0.0,
                ..self.clone()
            } != Self {
                elapsed: 0.0,
                ..next.clone()
            }
    }
}

/// Owned by the playback worker, so the controls stay right while the window is minimized.
pub(crate) struct MediaKeys {
    updates: Option<Sender<Status>>,
    last: Status,
    sent: std::time::Instant,
}

impl MediaKeys {
    pub(crate) fn start(commands: Sender<Command>) -> Self {
        let (updates, receiver) = mpsc::channel();
        #[cfg(any(windows, target_os = "linux"))]
        let started = std::thread::Builder::new()
            .name("bardwidth-media-keys".into())
            .spawn(move || platform::run(&commands, &receiver))
            .is_ok();
        #[cfg(not(any(windows, target_os = "linux")))]
        let started = {
            let _ = (commands, receiver);
            false
        };
        Self {
            updates: started.then_some(updates),
            last: Status::default(),
            sent: std::time::Instant::now(),
        }
    }

    pub(crate) fn update(&mut self, view: &View) {
        let Some(updates) = &self.updates else {
            return;
        };
        let status = Status::new(view);
        if !self
            .last
            .differs(&status, self.sent.elapsed().as_secs_f32())
        {
            return;
        }
        // The thread ends by itself when the desktop has no media controls.
        if updates.send(status.clone()).is_err() {
            self.updates = None;
            return;
        }
        self.last = status;
        self.sent = std::time::Instant::now();
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Button {
    Play,
    Pause,
    /// Linux desktops send one combined button. Windows reports which one it shows.
    #[cfg_attr(windows, allow(dead_code))]
    Toggle,
    Stop,
    Next,
    Previous,
}

/// Play and Pause are separate keys on some devices, and the player has one toggle.
fn command(button: Button, playback: Playback) -> Option<Command> {
    match (button, playback) {
        (Button::Play, Playback::Playing)
        | (Button::Pause, Playback::Stopped | Playback::Paused) => None,
        (Button::Play | Button::Pause | Button::Toggle, _) => Some(Command::Toggle),
        (Button::Stop, _) => Some(Command::Stop),
        (Button::Next, _) => Some(Command::Next),
        (Button::Previous, _) => Some(Command::Previous),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{catalog::SourceMode, import::Track};
    use std::sync::Arc;

    fn view() -> View {
        let mut view = View::default();
        let db = Arc::make_mut(&mut view.db);
        db.set_mode(SourceMode::Both);
        db.merge(vec![Track {
            id: "yt:sample00001".into(),
            title: "Example song".into(),
            artist: "Example artist".into(),
            ..Track::default()
        }]);
        view.current = Some("yt:sample00001".into());
        view.length = 200.0;
        view
    }

    #[test]
    fn separate_play_and_pause_keys_never_do_the_opposite() {
        for (button, playback, expected) in [
            (Button::Play, Playback::Paused, true),
            (Button::Play, Playback::Stopped, true),
            (Button::Play, Playback::Playing, false),
            (Button::Pause, Playback::Playing, true),
            (Button::Pause, Playback::Paused, false),
            (Button::Pause, Playback::Stopped, false),
            (Button::Toggle, Playback::Paused, true),
        ] {
            assert_eq!(
                matches!(command(button, playback), Some(Command::Toggle)),
                expected,
                "{button:?} while {playback:?}"
            );
        }
        assert!(matches!(
            command(Button::Next, Playback::Playing),
            Some(Command::Next)
        ));
    }

    #[test]
    fn ordinary_progress_is_silent_and_real_changes_are_reported() {
        let mut view = view();
        let first = Status::new(&view);
        assert_eq!(first.playback, Playback::Playing);
        assert!(first.song.as_ref().unwrap().artwork.is_some());
        assert!(Status::default().differs(&first, 0.0));
        view.elapsed = 5.0;
        assert!(!first.differs(&Status::new(&view), 5.2));
        view.elapsed = 90.0;
        assert!(
            first.differs(&Status::new(&view), 5.2),
            "a seek is reported"
        );
        view.elapsed = 5.0;
        view.paused = true;
        let paused = Status::new(&view);
        assert!(first.differs(&paused, 5.0));
        assert!(
            !paused.differs(&paused.clone(), 600.0),
            "a pause stays quiet"
        );
        view.current = None;
        assert_eq!(Status::new(&view).playback, Playback::Stopped);
    }
}
