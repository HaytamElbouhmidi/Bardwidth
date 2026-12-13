//! Bardwidth v0.16.0 | Explicit diagnostic export with no screen contents or personal paths.

use crate::engine::View;
use serde_json::{Value, json};
use std::{collections::VecDeque, sync::Arc, time::Instant};

pub struct History {
    started: Instant,
    previous: String,
    events: Arc<VecDeque<String>>,
}

impl Default for History {
    fn default() -> Self {
        Self {
            started: Instant::now(),
            previous: String::new(),
            events: Arc::default(),
        }
    }
}

fn playback_error(view: &View) -> &'static str {
    if view.playback_error.is_empty() {
        "none"
    } else if !view.retry_message.is_empty() {
        "temporary online failure"
    } else if view.playback_error.to_ascii_lowercase().contains("decode") {
        "audio decoder failure"
    } else if view
        .playback_error
        .to_ascii_lowercase()
        .contains("permission")
    {
        "music permission filter"
    } else {
        "playback requires attention"
    }
}

impl History {
    pub fn observe(&mut self, view: &View) -> Arc<VecDeque<String>> {
        let current = format!(
            "capture={:?}/{:?}, activity={}, scene={:?}, response={:?}/{:?}, playing={}, paused={}, error={}",
            view.capture_status.mode,
            view.capture_status.issue,
            view.live_reading.activity,
            view.live_reading.scene,
            view.playback_response.reason,
            view.playback_response.action,
            view.current.is_some(),
            view.paused,
            playback_error(view)
        );
        if current != self.previous {
            let events = Arc::make_mut(&mut self.events);
            events.push_back(format!("{} s: {current}", self.started.elapsed().as_secs()));
            while events.len() > 64 {
                events.pop_front();
            }
            self.previous = current;
        }
        self.events.clone()
    }
}

fn state(view: &View) -> Value {
    json!({
        "report_version": 1,
        "app_version": env!("CARGO_PKG_VERSION"),
        "platform": std::env::consts::OS,
        "architecture": std::env::consts::ARCH,
        "output": {
            "choice": if view.db.output_device.is_some() { "selected device" } else { "system default" },
            "listed_devices": view.audio_devices.len(),
            "unavailable": !view.audio_device_error.is_empty(),
            "observation_scope": view.db.playback.audio_scope,
            "consistent_volume": view.db.playback.consistent_volume,
        },
        "capture": {
            "mode": format!("{:?}", view.capture_status.mode),
            "status": format!("{:?}", view.capture_status.issue),
            "monitor": view.db.capture_monitor.as_ref().and_then(|id| view.monitors.iter().position(|monitor| &monitor.id == id)).map(|index| index + 1),
            "main_display_default": view.db.capture_monitor.is_none(),
            "listed_monitors": view.monitors.len(),
            "pinned_source": view.following_pin,
            "sharing_active": view.screen_share.active,
        },
        "reading": {
            "activity": view.live_reading.activity,
            "mood": view.live_reading.mood,
            "energy": view.live_reading.energy,
            "scene": view.live_reading.scene,
            "provisional": view.live_reading.provisional,
        },
        "playback": {
            "playing": view.current.is_some(),
            "paused": view.paused,
            "automatic_response": format!("{:?}", view.playback_response.action),
            "response_reason": format!("{:?}", view.playback_response.reason),
            "searching": view.discovering,
            "buffering": view.loading.is_some(),
            "buffered_tracks": view.buffered_tracks,
            "preparing_tracks": view.preparing_tracks,
            "preparing_file": view.preparing_local.is_some(),
            "retry_pending": !view.retry_message.is_empty(),
            "error": playback_error(view),
            "queue_requests": view.db.requests.len(),
            "automatic_queue": view.auto_queue.len(),
        },
        "filters": {
            "source": view.db.mode,
            "categories": view.db.music_categories,
            "streaming_safe": view.db.stream_safe,
            "youtube_game_music_only": view.db.youtube_game_music_only,
            "liked_only": view.db.liked_only,
            "surprise_me": view.db.surprise_me,
            "excluded_genre_count": view.db.genres.len(),
            "counts": view.filter_counts,
        },
        "storage": { "read_warning": !view.storage_error.is_empty(), "backup_available": view.backup.is_some() },
        "recent_events": view.diagnostic_events,
        "privacy": "No screenshots, OCR text, window titles, filenames, paths, track identities, device names or account details are included."
    })
}

pub fn report(view: &View) -> String {
    serde_json::to_string_pretty(&state(view))
        .unwrap_or_else(|_| "Could not prepare the diagnostic report.".into())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn report_omits_document_names_paths_track_details_and_raw_errors() {
        let mut view = View::default();
        let private = "PRIVATE_DOCUMENT_USER_SECRET";
        view.game = Some(private.into());
        view.message = private.into();
        view.storage_error = private.into();
        view.playback_error = private.into();
        view.output_device_name = private.into();
        view.pinned_source = Some(private.into());
        view.current = Some(private.into());
        Arc::make_mut(&mut view.db).output_device = Some(private.into());
        Arc::make_mut(&mut view.db).capture_monitor = Some(private.into());
        let mut history = History::default();
        view.diagnostic_events = history.observe(&view);
        let text = report(&view);
        assert!(!text.contains(private));
        assert!(text.contains(env!("CARGO_PKG_VERSION")));
        assert!(serde_json::from_str::<Value>(&text).is_ok());
    }
}
