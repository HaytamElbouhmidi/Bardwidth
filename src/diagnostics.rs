//! Bardwidth v0.20.1 | Private capture, music continuity and transition diagnostics.

use crate::engine::View;
use serde_json::{Value, json};
use std::{
    collections::VecDeque,
    sync::Arc,
    time::{Duration, Instant},
};

pub struct History {
    started: Instant,
    previous: String,
    last_recorded: Option<Instant>,
    events: Arc<VecDeque<String>>,
}

impl Default for History {
    fn default() -> Self {
        Self {
            started: Instant::now(),
            previous: String::new(),
            last_recorded: None,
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
        self.observe_at(view, Instant::now())
    }

    fn observe_at(&mut self, view: &View, now: Instant) -> Arc<VecDeque<String>> {
        let current = format!(
            "capture={:?}/{:?}, activity={}, scene={:?}, evidence={}, interruption={:?}/{:?}, adaptive={:?}, music={}/{:?}, starts={}, switches={}, playing={}, paused={}, error={}",
            view.capture_status.mode,
            view.capture_status.issue,
            view.live_reading.activity,
            view.live_reading.scene,
            view.live_reading.source,
            view.playback_response.reason,
            view.playback_response.action,
            view.adaptive_response,
            view.energy,
            view.mood,
            view.tracks_started,
            view.automatic_transitions,
            view.current.is_some(),
            view.paused,
            playback_error(view)
        );
        if current != self.previous
            || self
                .last_recorded
                .is_none_or(|last| now.saturating_duration_since(last) >= Duration::from_secs(30))
        {
            let events = Arc::make_mut(&mut self.events);
            let captures = view.capture_diagnostics;
            events.push_back(format!(
                "{} s: {current}, visual={}/{}, text={}/{}",
                now.saturating_duration_since(self.started).as_secs(),
                captures.visual_frames,
                captures.visual_attempts,
                captures.text_frames,
                captures.text_attempts,
            ));
            while events.len() > 256 {
                events.pop_front();
            }
            self.previous = current;
            self.last_recorded = Some(now);
        }
        self.events.clone()
    }
}

fn state(view: &View) -> Value {
    json!({
        "report_version": 3,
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
            "automatic_display_follow": view.db.capture_monitor.is_none(),
            "target_mode": view.db.target_mode,
            "listed_monitors": view.monitors.len(),
            "pinned_source": view.following_pin,
            "sharing_active": view.screen_share.active,
            "observations": view.capture_diagnostics,
        },
        "reading": {
            "activity": view.live_reading.activity,
            "mood": view.live_reading.mood,
            "energy": view.live_reading.energy,
            "scene": view.live_reading.scene,
            "evidence": view.live_reading.source,
            "provisional": view.live_reading.provisional,
        },
        "playback": {
            "playing": view.current.is_some(),
            "paused": view.paused,
            "interruption_action": format!("{:?}", view.playback_response.action),
            "interruption_reason": format!("{:?}", view.playback_response.reason),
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
        "adaptive_music": {
            "enabled": view.db.adaptive,
            "automatic_queue_enabled": view.db.auto_queue,
            "queue_mode": view.db.auto_queue_mode,
            "decision": format!("{:?}", view.adaptive_response),
            "desired_energy": view.energy,
            "desired_mood": view.mood,
            "tracks_started_this_session": view.tracks_started,
            "scene_transitions_this_session": view.automatic_transitions,
            "local_match_data_ready": view.league_signal_ready,
            "configured_crossfade_s": view.db.fade,
            "last_transition_fade_s": view.last_transition_fade,
            "saved_recording_history": view.db.recent_recording_count(),
            "current_song_age_s": view.elapsed.max(0.0).round(),
            "current_song_length_s": view.length.max(0.0).round(),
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
        view.capture_diagnostics.windows_gpu_attempts = 17;
        view.capture_diagnostics.windows_gpu_new_frames = 4;
        view.capture_diagnostics.windows_gpu_unchanged_checks = 9;
        view.last_transition_fade = Some(3.0);
        Arc::make_mut(&mut view.db).output_device = Some(private.into());
        Arc::make_mut(&mut view.db).capture_monitor = Some(private.into());
        let mut history = History::default();
        view.diagnostic_events = history.observe(&view);
        let text = report(&view);
        assert!(!text.contains(private));
        assert!(text.contains(env!("CARGO_PKG_VERSION")));
        let parsed = serde_json::from_str::<Value>(&text).unwrap();
        assert_eq!(parsed["report_version"], 3);
        let observations = &parsed["capture"]["observations"];
        assert_eq!(observations["windows_gpu_attempts"], 17);
        assert_eq!(observations["windows_gpu_new_frames"], 4);
        assert_eq!(observations["windows_gpu_unchanged_checks"], 9);
        assert_eq!(parsed["adaptive_music"]["last_transition_fade_s"], 3.0);
    }

    #[test]
    fn unchanged_state_has_a_bounded_heartbeat_and_transitions_are_distinct() {
        let mut history = History::default();
        let started = history.started;
        let mut view = View::default();
        assert_eq!(history.observe_at(&view, started).len(), 1);
        assert_eq!(
            history
                .observe_at(&view, started + Duration::from_secs(29))
                .len(),
            1
        );
        assert_eq!(
            history
                .observe_at(&view, started + Duration::from_secs(30))
                .len(),
            2
        );
        view.adaptive_response = crate::adaptive_music::Status::Preparing;
        assert_eq!(
            history
                .observe_at(&view, started + Duration::from_secs(31))
                .len(),
            3
        );
        view.automatic_transitions = 1;
        view.tracks_started = 2;
        for tick in 2..=400 {
            history.observe_at(&view, started + Duration::from_secs(tick * 30));
        }
        assert_eq!(history.events.len(), 256);
        assert!(
            history
                .events
                .back()
                .unwrap()
                .contains("starts=2, switches=1")
        );
    }
}
