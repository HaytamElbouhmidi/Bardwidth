//! Bardwidth v0.22.0 | The Windows media overlay, keyboard media keys and headset buttons.

use super::{Button, Playback, Status, command};
use crate::engine::Command;
use std::{
    sync::{
        Arc, Mutex,
        mpsc::{Receiver, RecvTimeoutError, Sender},
    },
    time::Duration,
};
use windows::{
    Foundation::{TypedEventHandler, Uri},
    Media::{
        MediaPlaybackStatus, MediaPlaybackType, SystemMediaTransportControls,
        SystemMediaTransportControlsButton as Key,
        SystemMediaTransportControlsButtonPressedEventArgs as Pressed,
    },
    Storage::Streams::RandomAccessStreamReference,
    Win32::{
        Foundation::HWND,
        System::{
            Com::{COINIT_APARTMENTTHREADED, CoInitializeEx, CoUninitialize},
            WinRT::ISystemMediaTransportControlsInterop,
        },
        UI::WindowsAndMessaging::{
            CreateWindowExW, DestroyWindow, DispatchMessageW, MSG, PM_REMOVE, PeekMessageW,
            WINDOW_EX_STYLE, WINDOW_STYLE,
        },
    },
    core::{HSTRING, Result, factory, w},
};

const MESSAGE_INTERVAL: Duration = Duration::from_millis(200);

/// Releases COM on this thread after every object that uses it is gone.
struct Apartment;

impl Drop for Apartment {
    fn drop(&mut self) {
        // This thread initialized COM once in run.
        unsafe { CoUninitialize() };
    }
}

/// Windows ties media controls to a window. This one is never shown.
struct HiddenWindow(HWND);

impl Drop for HiddenWindow {
    fn drop(&mut self) {
        // The window belongs to this thread and is destroyed once.
        unsafe {
            let _ = DestroyWindow(self.0);
        }
    }
}

pub(super) fn run(commands: &Sender<Command>, updates: &Receiver<Status>) {
    // The result says whether this thread now owns a COM apartment.
    if unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED) }.is_err() {
        return;
    }
    let _apartment = Apartment;
    // Windows editions without media features return an error, and playback goes on without keys.
    let _ = serve(commands, updates);
}

fn serve(commands: &Sender<Command>, updates: &Receiver<Status>) -> Result<()> {
    // A plain system window class needs no registration or message handler of its own.
    let window = HiddenWindow(unsafe {
        CreateWindowExW(
            WINDOW_EX_STYLE(0),
            w!("STATIC"),
            w!("Bardwidth media keys"),
            WINDOW_STYLE(0),
            0,
            0,
            0,
            0,
            None,
            None,
            None,
            None,
        )
    });
    if window.0.0 == 0 {
        return Err(windows::core::Error::from_win32());
    }
    let interop: ISystemMediaTransportControlsInterop =
        factory::<SystemMediaTransportControls, ISystemMediaTransportControlsInterop>()?;
    // The window stays valid until this function returns.
    let controls: SystemMediaTransportControls = unsafe { interop.GetForWindow(window.0)? };
    let playback = Arc::new(Mutex::new(Playback::Stopped));
    let sender = Mutex::new(commands.clone());
    let current = Arc::clone(&playback);
    let handler = TypedEventHandler::<SystemMediaTransportControls, Pressed>::new(
        move |_, arguments: &Option<Pressed>| {
            let Some(arguments) = arguments else {
                return Ok(());
            };
            let button = match arguments.Button()? {
                Key::Play => Button::Play,
                Key::Pause => Button::Pause,
                Key::Stop => Button::Stop,
                Key::Next => Button::Next,
                Key::Previous => Button::Previous,
                _ => return Ok(()),
            };
            let state = *current.lock().unwrap_or_else(|error| error.into_inner());
            if let Some(command) = command(button, state) {
                let sender = sender.lock().unwrap_or_else(|error| error.into_inner());
                let _ = sender.send(command);
            }
            Ok(())
        },
    );
    let registration = controls.ButtonPressed(&handler)?;
    controls.SetIsPlayEnabled(true)?;
    controls.SetIsPauseEnabled(true)?;
    controls.SetIsStopEnabled(true)?;
    controls.SetIsNextEnabled(true)?;
    let mut shown = Status::default();
    loop {
        match updates.recv_timeout(MESSAGE_INTERVAL) {
            Ok(mut status) => {
                while let Ok(newer) = updates.try_recv() {
                    status = newer;
                }
                *playback.lock().unwrap_or_else(|error| error.into_inner()) = status.playback;
                show(&controls, &shown, &status)?;
                shown = status;
            }
            Err(RecvTimeoutError::Timeout) => {}
            Err(RecvTimeoutError::Disconnected) => break,
        }
        let mut message = MSG::default();
        // The structure outlives each call and only this thread's messages are read.
        unsafe {
            while PeekMessageW(&mut message, HWND::default(), 0, 0, PM_REMOVE).as_bool() {
                DispatchMessageW(&message);
            }
        }
    }
    controls.RemoveButtonPressed(registration)?;
    controls.SetIsEnabled(false)
}

fn show(controls: &SystemMediaTransportControls, shown: &Status, status: &Status) -> Result<()> {
    // Other players keep the keys until Bardwidth has played something.
    controls.SetIsEnabled(status.song.is_some() || shown.song.is_some())?;
    controls.SetIsPreviousEnabled(status.can_go_back || status.song.is_some())?;
    controls.SetPlaybackStatus(match status.playback {
        Playback::Stopped => MediaPlaybackStatus::Stopped,
        Playback::Playing => MediaPlaybackStatus::Playing,
        Playback::Paused => MediaPlaybackStatus::Paused,
    })?;
    if shown.song == status.song {
        return Ok(());
    }
    let display = controls.DisplayUpdater()?;
    let Some(song) = &status.song else {
        return Ok(());
    };
    display.ClearAll()?;
    display.SetType(MediaPlaybackType::Music)?;
    let music = display.MusicProperties()?;
    music.SetTitle(&HSTRING::from(song.title.as_str()))?;
    music.SetArtist(&HSTRING::from(song.artist.as_str()))?;
    music.SetAlbumTitle(&HSTRING::from(song.album.as_str()))?;
    if let Some(artwork) = &song.artwork {
        let picture = Uri::CreateUri(&HSTRING::from(artwork.as_str()))
            .and_then(|address| RandomAccessStreamReference::CreateFromUri(&address));
        if let Ok(picture) = picture {
            display.SetThumbnail(&picture)?;
        }
    }
    display.Update()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::media_keys::Song;
    use std::sync::mpsc;
    use windows::Media::Control::GlobalSystemMediaTransportControlsSessionManager as Sessions;

    #[test]
    #[ignore = "Uses the media overlay of a signed-in Windows desktop"]
    fn windows_shows_the_song_and_forwards_its_pause_button() {
        let (commands, pressed) = mpsc::channel();
        let (updates, receiver) = mpsc::channel();
        let worker = std::thread::spawn(move || run(&commands, &receiver));
        updates
            .send(Status {
                song: Some(Song {
                    id: "sample".into(),
                    title: "Bardwidth example song".into(),
                    artist: "Example artist".into(),
                    seconds: 200.0,
                    ..Song::default()
                }),
                playback: Playback::Playing,
                volume: 0.7,
                ..Status::default()
            })
            .unwrap();
        let sessions = Sessions::RequestAsync().unwrap().get().unwrap();
        let mut found = None;
        for _ in 0..40 {
            std::thread::sleep(Duration::from_millis(250));
            found = sessions.GetSessions().unwrap().into_iter().find(|session| {
                session
                    .TryGetMediaPropertiesAsync()
                    .and_then(|properties| properties.get())
                    .and_then(|properties| properties.Title())
                    .is_ok_and(|title| title == "Bardwidth example song")
            });
            if found.is_some() {
                break;
            }
        }
        let session = found.expect("Windows never listed the Bardwidth song.");
        assert!(session.TryPauseAsync().unwrap().get().unwrap());
        assert!(matches!(
            pressed.recv_timeout(Duration::from_secs(5)),
            Ok(Command::Toggle)
        ));
        drop(updates);
        worker.join().unwrap();
    }
}
