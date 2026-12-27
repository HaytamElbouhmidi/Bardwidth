//! Bardwidth v0.24.0 | Bounded private diagnostics with optional decision traces.

use crate::{catalog::Catalog, engine::View, scenes::Evidence};
use serde::Serialize;
use serde_json::{Value, json};
use std::{
    collections::{VecDeque, hash_map::RandomState},
    hash::BuildHasher,
    sync::Arc,
    time::{Duration, Instant},
};

const VERBOSE_CAPACITY: usize = 2048;
const START_BATCH_CAPACITY: usize = 16;
const DECISION_BATCH_CAPACITY: usize = 8;
const VERBOSE_INTERVAL: Duration = Duration::from_secs(1);
const VERBOSE_HEARTBEAT: Duration = Duration::from_secs(5);

/// Raw identifiers stay inside the engine view and are never serialized.
#[derive(Clone, Debug, Default)]
pub(crate) struct DecisionDetail {
    pub current: Option<String>,
    pub candidate: Option<String>,
    pub track_generation: u64,
    pub request_generation: Option<u64>,
    pub current_fit: Option<(u8, u8, u16)>,
    pub candidate_fit: Option<(u8, u8, u16)>,
    pub candidate_recent_repeat: Option<bool>,
    pub candidate_rejected: bool,
    pub evidence: Option<Evidence>,
    pub evidence_fresh: bool,
    pub stage: &'static str,
    pub reason: &'static str,
    pub timing: Option<crate::adaptive_music::Timing>,
}

#[derive(Clone, Copy, Debug, Serialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum StartOrigin {
    Requested,
    Resume,
    SceneTransition,
    AutomaticQueue,
    PlaybackStart,
}

pub(crate) struct StartDetail {
    pub previous: Option<String>,
    pub previous_age_s: f32,
    pub origin: StartOrigin,
    pub fade_s: f32,
}

#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize)]
struct RecordingRef {
    item: String,
    recording: Option<String>,
    source: &'static str,
}

#[derive(Clone, Serialize)]
struct RetainedRecording {
    recording: String,
    resolved_in_library: bool,
}

#[derive(Clone, Serialize)]
struct PlaybackStart {
    session_elapsed_ms: u64,
    track_generation: u64,
    current: Option<RecordingRef>,
    previous: Option<RecordingRef>,
    previous_song_age_ms: u64,
    origin: StartOrigin,
    fade_ms: u64,
}

#[derive(Clone, Serialize)]
struct VerboseDecision {
    stage: &'static str,
    reason: &'static str,
    track_generation: u64,
    request_generation: Option<u64>,
    current: Option<RecordingRef>,
    candidate: Option<RecordingRef>,
    current_fit: Option<(u8, u8, u16)>,
    candidate_fit: Option<(u8, u8, u16)>,
    candidate_recent_repeat: Option<bool>,
    candidate_rejected: bool,
    evidence: Option<&'static str>,
    evidence_fresh: bool,
    timing: Option<crate::adaptive_music::Timing>,
}

#[derive(Clone, Serialize)]
struct VerboseEvent {
    session_elapsed_ms: u64,
    status: String,
    reason: &'static str,
    scene: Option<crate::profile::Situation>,
    desired_energy: u8,
    desired_mood: crate::profile::Mood,
    current: Option<RecordingRef>,
    track_generation: u64,
    song_age_ms: u64,
    paused: bool,
    pending_preparation: bool,
    online_preparations: usize,
    buffered_tracks: usize,
    local_preparation: bool,
    capture_mode: String,
    capture_issue: String,
    capture: crate::game::CaptureDiagnostics,
    game_activity: Value,
    local_match_data_ready: Option<bool>,
    decision: Option<VerboseDecision>,
    playback_starts: Vec<PlaybackStart>,
    deferred_rejections: Vec<VerboseDecision>,
}

/// Only anonymous references and typed, bounded observations enter this snapshot.
#[derive(Clone, Default)]
pub(crate) struct VerboseSnapshot {
    active: bool,
    capture_started_ms: Option<u64>,
    events: Arc<VecDeque<Arc<VerboseEvent>>>,
    dropped_events: u64,
    coalesced_polls: u64,
    dropped_start_details: u64,
    dropped_decision_details: u64,
    baseline: Arc<Vec<RetainedRecording>>,
    identity: Arc<RandomState>,
}

impl VerboseSnapshot {
    fn token(&self, domain: &str, key: &str) -> String {
        format!("{domain}-{:016x}", self.identity.hash_one((domain, key)))
    }

    fn recording(&self, db: &Catalog, id: Option<&str>) -> Option<RecordingRef> {
        let id = id?;
        let source = db.find(id).map_or("unresolved", |song| {
            if song.video_id().is_some() {
                "online"
            } else {
                "local"
            }
        });
        Some(RecordingRef {
            item: self.token("item", id),
            recording: db.recording_key(id).map(|key| self.token("recording", key)),
            source,
        })
    }

    fn retained(&self, db: &Catalog) -> Vec<RetainedRecording> {
        db.diagnostic_recent_recordings()
            .map(|(key, resolved)| RetainedRecording {
                recording: self.token("recording", key),
                resolved_in_library: resolved,
            })
            .collect()
    }

    fn decision(&self, db: &Catalog, detail: &DecisionDetail) -> VerboseDecision {
        VerboseDecision {
            stage: detail.stage,
            reason: detail.reason,
            track_generation: detail.track_generation,
            request_generation: detail.request_generation,
            current: self.recording(db, detail.current.as_deref()),
            candidate: self.recording(db, detail.candidate.as_deref()),
            current_fit: detail.current_fit,
            candidate_fit: detail.candidate_fit,
            candidate_recent_repeat: detail.candidate_recent_repeat,
            candidate_rejected: detail.candidate_rejected,
            evidence: detail.evidence.map(Evidence::label),
            evidence_fresh: detail.evidence_fresh,
            timing: detail.timing,
        }
    }

    fn report(&self, view: &View) -> Value {
        if !view.db.verbose_logging {
            return json!({"enabled": false, "retained_events": 0, "dropped_oldest_events": 0, "events": []});
        }
        json!({
            "enabled": true,
            "capture_started_session_ms": self.capture_started_ms,
            "capacity_events": VERBOSE_CAPACITY,
            "minimum_sample_interval_ms": VERBOSE_INTERVAL.as_millis() as u64,
            "unchanged_state_heartbeat_ms": VERBOSE_HEARTBEAT.as_millis() as u64,
            "retained_events": self.events.len(),
            "dropped_oldest_events": self.dropped_events,
            "polls_coalesced_by_rate_limit": self.coalesced_polls,
            "dropped_start_details": self.dropped_start_details,
            "dropped_decision_details": self.dropped_decision_details,
            "oldest_retained_session_ms": self.events.front().map(|event| event.session_elapsed_ms),
            "newest_retained_session_ms": self.events.back().map(|event| event.session_elapsed_ms),
            "recording_reference_scope": "Anonymous references are valid only within this verbose capture. Matching recording references include known copies and audio matches.",
            "fit_order": ["energy_distance", "mood_distance", "secondary_preferences"],
            "recent_recordings_at_enable": self.baseline,
            "recent_recordings_at_copy": self.retained(&view.db),
            "events": self.events,
        })
    }
}

pub struct History {
    started: Instant,
    previous: String,
    last_recorded: Option<Instant>,
    events: Arc<VecDeque<String>>,
    verbose: VerboseSnapshot,
    last_verbose_sample: Option<Instant>,
    last_verbose_event: Option<Instant>,
    previous_verbose: Option<u64>,
    pending_starts: VecDeque<PlaybackStart>,
    pending_decisions: VecDeque<VerboseDecision>,
}

impl Default for History {
    fn default() -> Self {
        Self {
            started: Instant::now(),
            previous: String::new(),
            last_recorded: None,
            events: Arc::default(),
            verbose: VerboseSnapshot::default(),
            last_verbose_sample: None,
            last_verbose_event: None,
            previous_verbose: None,
            pending_starts: VecDeque::new(),
            pending_decisions: VecDeque::new(),
        }
    }
}

fn milliseconds(seconds: f32) -> u64 {
    if seconds.is_finite() {
        (seconds.max(0.0) * 1000.0).round() as u64
    } else {
        0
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

    pub(crate) fn configure_verbose(&mut self, view: &View, now: Instant) {
        if self.verbose.active == view.db.verbose_logging {
            return;
        }
        self.verbose = VerboseSnapshot::default();
        self.last_verbose_sample = None;
        self.last_verbose_event = None;
        self.previous_verbose = None;
        self.pending_starts.clear();
        self.pending_decisions.clear();
        if view.db.verbose_logging {
            self.verbose.active = true;
            self.verbose.capture_started_ms =
                Some(now.saturating_duration_since(self.started).as_millis() as u64);
            self.verbose.baseline = Arc::new(self.verbose.retained(&view.db));
        }
    }

    pub(crate) fn verbose_snapshot(&self) -> VerboseSnapshot {
        self.verbose.clone()
    }

    pub(crate) fn rejected_start(&mut self, view: &View, now: Instant) {
        self.configure_verbose(view, now);
        if !self.verbose.active {
            return;
        }
        let Some(detail) = &view.diagnostic_detail else {
            return;
        };
        if self.pending_decisions.len() >= DECISION_BATCH_CAPACITY {
            self.pending_decisions.pop_front();
            self.verbose.dropped_decision_details =
                self.verbose.dropped_decision_details.saturating_add(1);
        }
        self.pending_decisions
            .push_back(self.verbose.decision(&view.db, detail));
    }

    pub(crate) fn track_started(&mut self, view: &View, detail: StartDetail, now: Instant) {
        if !view.db.verbose_logging || !self.verbose.active {
            return;
        }
        if self.pending_starts.len() >= START_BATCH_CAPACITY {
            self.pending_starts.pop_front();
            self.verbose.dropped_start_details =
                self.verbose.dropped_start_details.saturating_add(1);
        }
        self.pending_starts.push_back(PlaybackStart {
            session_elapsed_ms: now.saturating_duration_since(self.started).as_millis() as u64,
            track_generation: view.tracks_started,
            current: self.verbose.recording(&view.db, view.current.as_deref()),
            previous: self.verbose.recording(&view.db, detail.previous.as_deref()),
            previous_song_age_ms: milliseconds(detail.previous_age_s),
            origin: detail.origin,
            fade_ms: milliseconds(detail.fade_s),
        });
    }

    fn observe_verbose(&mut self, view: &View, now: Instant) {
        self.configure_verbose(view, now);
        if !self.verbose.active {
            return;
        }
        if self
            .last_verbose_sample
            .is_some_and(|last| now.saturating_duration_since(last) < VERBOSE_INTERVAL)
        {
            self.verbose.coalesced_polls = self.verbose.coalesced_polls.saturating_add(1);
            return;
        }
        self.last_verbose_sample = Some(now);
        let current = self.verbose.recording(&view.db, view.current.as_deref());
        let decision = view
            .diagnostic_detail
            .as_ref()
            .map(|detail| self.verbose.decision(&view.db, detail));
        let state = format!(
            "{:?}/{:?}/{:?}/{:?}/{:?}/{:?}/{:?}",
            view.action.map(|action| action.pace),
            view.adaptive_response,
            view.scene,
            view.capture_status,
            view.paused,
            view.pending_playback,
            view.league_signal_ready
        );
        let signature = self.verbose.identity.hash_one((
            state,
            &current,
            view.tracks_started,
            decision.as_ref().map(|detail| {
                (
                    &detail.candidate,
                    detail.reason,
                    detail.candidate_recent_repeat,
                    detail.candidate_rejected,
                )
            }),
        ));
        if self.previous_verbose == Some(signature)
            && self.pending_starts.is_empty()
            && self.pending_decisions.is_empty()
            && self
                .last_verbose_event
                .is_some_and(|last| now.saturating_duration_since(last) < VERBOSE_HEARTBEAT)
        {
            return;
        }
        let event = VerboseEvent {
            session_elapsed_ms: now.saturating_duration_since(self.started).as_millis() as u64,
            status: format!("{:?}", view.adaptive_response),
            reason: view.adaptive_response.label(),
            scene: view.scene,
            desired_energy: view.energy,
            desired_mood: view.mood,
            current,
            track_generation: view.tracks_started,
            song_age_ms: milliseconds(view.elapsed),
            paused: view.paused,
            pending_preparation: view.pending_playback || view.loading.is_some(),
            online_preparations: view.preparing_tracks,
            buffered_tracks: view.buffered_tracks,
            local_preparation: view.preparing_local.is_some(),
            capture_mode: format!("{:?}", view.capture_status.mode),
            capture_issue: format!("{:?}", view.capture_status.issue),
            capture: view.capture_diagnostics,
            local_match_data_ready: view.league_signal_ready,
            game_activity: activity(view),
            decision,
            playback_starts: self.pending_starts.drain(..).collect(),
            deferred_rejections: self.pending_decisions.drain(..).collect(),
        };
        let events = Arc::make_mut(&mut self.verbose.events);
        if events.len() >= VERBOSE_CAPACITY {
            events.pop_front();
            self.verbose.dropped_events = self.verbose.dropped_events.saturating_add(1);
        }
        events.push_back(Arc::new(event));
        self.previous_verbose = Some(signature);
        self.last_verbose_event = Some(now);
    }

    fn observe_at(&mut self, view: &View, now: Instant) -> Arc<VecDeque<String>> {
        self.observe_verbose(view, now);
        let current = format!(
            "capture={:?}/{:?}, pace={:?}, activity={}, scene={:?}, interruption={:?}/{:?}, adaptive={:?}, music={}/{:?}, starts={}, switches={}, match_data={:?}, playing={}, paused={}, error={}",
            view.capture_status.mode,
            view.capture_status.issue,
            view.action.map(|action| action.pace),
            view.live_reading.activity,
            view.live_reading.scene,
            view.playback_response.reason,
            view.playback_response.action,
            view.adaptive_response,
            view.energy,
            view.mood,
            view.tracks_started,
            view.automatic_transitions,
            view.league_signal_ready,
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
                "{} s: {current}, song_age={}s, visual={}/{}, text={}/{}",
                now.saturating_duration_since(self.started).as_secs(),
                view.elapsed.max(0.0).round(),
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

/// How busy the game was and what that was based on. Numbers only, never a name.
fn activity(view: &View) -> Value {
    view.action.map_or(Value::Null, |action| {
        json!({
            "pace": action.pace.label(),
            "percent": (action.level * 100.0).round() as u8,
            "hears": action.hears,
            "sees": action.sees,
        })
    })
}

/// Playlists as numbers. Their titles, links and songs stay out of the report.
fn playlists(view: &View) -> Value {
    let only = view.db.only().map(|playlist| {
        let held = view.db.held_back(playlist);
        json!({
            "order": playlist.order,
            "songs": playlist.track_ids.len(),
            "checked": playlist.kept().count(),
            "arranged_by_hand": !playlist.on_youtube.is_empty(),
            "outside_filters": held.filters,
            "other_source": held.source,
            "no_streaming_permission": held.streaming,
            "blocked": held.blocked,
            "plays_despite_filters": view.db.has_exceptions(playlist),
            "not_heard_yet": view.db.songs_to_hear(playlist).count(),
        })
    });
    json!({
        "saved": view.db.playlists.len(),
        "loading": view.importing_playlist,
        "last_link_failed": !view.playlist_error.is_empty(),
        "plays_alone": only,
    })
}

fn state(view: &View) -> Value {
    json!({
        "report_version": 3,
        "app_version": crate::DISPLAY_VERSION,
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
            "noticed_by": view.live_reading.source,
            "provisional": view.live_reading.provisional,
            "game_activity": activity(view),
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
            "current_song_age_s": view.elapsed.max(0.0).round(),
            "current_song_length_s": view.length.max(0.0).round(),
            "configured_crossfade_s": view.db.fade,
            "songs_play_at_least": view.db.play_at_least,
            "softer_in_quiet_moments": view.db.softer_when_quiet,
            "softness_now": view.softness,
            "current_song_energy": view.track().map(|song| song.energy),
            "songs_not_measured_yet": view.unmeasured,
        },
        "playlists": playlists(view),
        "rotation": {
            "eligible_recordings": view.db.eligible_recording_count(),
            "fresh_eligible_recordings": view.db.fresh_eligible_count(),
            "retained_recording_history": view.db.retained_history_count(),
        },
        "filters": {
            "source": view.db.mode,
            "categories": view.db.music_categories,
            "streaming_safe": view.db.stream_safe,
            "youtube_game_music_only": view.db.youtube_game_music_only,
            "liked_only": view.db.liked_only,
            "surprise_me": view.db.surprise_me,
            "excluded_genre_count": view.db.genres.len(),
            "language_rule": view.db.language.mode,
            "language_count": view.db.language.languages.len(),
            "skipped_versions": view.db.skipped_versions,
            "blocked_word_count": view.db.blocked_words.len(),
            "blocked_channel_count": view.db.blocked_channels.len(),
            "wrong_music_count": view.db.unsuitable.len(),
            "counts": view.filter_counts,
        },
        "storage": { "read_warning": !view.storage_error.is_empty(), "backup_available": view.backup.is_some() },
        "recent_events": view.diagnostic_events,
        "verbose_logging": view.verbose_diagnostics.report(view),
        "privacy": "No screenshots, OCR text, window titles, filenames, paths, song names, playlist names, source identifiers, device names or account details are included. Verbose recording references are anonymous and change when a new capture begins."
    })
}

pub fn report(view: &View) -> String {
    serde_json::to_string_pretty(&state(view))
        .unwrap_or_else(|_| "Could not prepare the diagnostic report.".into())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn logging_view() -> View {
        let mut view = View::default();
        Arc::make_mut(&mut view.db).verbose_logging = true;
        view
    }

    fn publish(history: &mut History, view: &mut View, now: Instant) {
        view.diagnostic_events = history.observe_at(view, now);
        view.verbose_diagnostics = history.verbose_snapshot();
    }

    fn song(id: &str) -> crate::import::Track {
        crate::import::Track {
            id: id.into(),
            title: format!("Private title {id}"),
            artist: format!("Private composer {id}"),
            path: format!("/private/music/{id}.flac").into(),
            energy: 2,
            mood_override: Some(crate::profile::Mood::Tense),
            ..crate::import::Track::default()
        }
    }

    #[test]
    fn verbose_sampling_is_rate_limited_and_old_history_is_counted_when_dropped() {
        let mut view = logging_view();
        let mut history = History::default();
        let started = history.started;
        publish(&mut history, &mut view, started);
        for tick in 1..1000 {
            view.paused = tick % 2 == 0;
            publish(
                &mut history,
                &mut view,
                started + Duration::from_millis(tick),
            );
        }
        assert_eq!(history.verbose.events.len(), 1);
        assert_eq!(history.verbose.coalesced_polls, 999);
        for tick in 1..=VERBOSE_CAPACITY + 5 {
            view.tracks_started = tick as u64;
            publish(
                &mut history,
                &mut view,
                started + Duration::from_secs(tick as u64),
            );
        }
        assert_eq!(history.verbose.events.len(), VERBOSE_CAPACITY);
        assert_eq!(history.verbose.dropped_events, 6);
        let report = state(&view);
        assert_eq!(
            report["verbose_logging"]["retained_events"],
            VERBOSE_CAPACITY
        );
        assert_eq!(report["verbose_logging"]["dropped_oldest_events"], 6);
        assert!(
            report["verbose_logging"]["oldest_retained_session_ms"]
                .as_u64()
                .unwrap()
                > 0
        );
    }

    #[test]
    fn verbose_unchanged_state_has_a_five_second_heartbeat() {
        let mut view = logging_view();
        let mut history = History::default();
        let started = history.started;
        for second in 0..5 {
            publish(
                &mut history,
                &mut view,
                started + Duration::from_secs(second),
            );
        }
        assert_eq!(history.verbose.events.len(), 1);
        publish(&mut history, &mut view, started + Duration::from_secs(5));
        assert_eq!(history.verbose.events.len(), 2);
    }

    #[test]
    fn verbose_starts_and_deferred_rejections_survive_later_decisions_and_stay_bounded() {
        let mut view = logging_view();
        let current = song("PRIVATE_RECORDING_SOURCE");
        Arc::make_mut(&mut view.db).merge(vec![current.clone()]);
        view.current = Some(current.id.clone());
        let mut history = History::default();
        let started = history.started;
        history.configure_verbose(&view, started);
        for generation in 1..=20 {
            view.tracks_started = generation;
            history.track_started(
                &view,
                StartDetail {
                    previous: Some(current.id.clone()),
                    previous_age_s: 0.5,
                    origin: StartOrigin::SceneTransition,
                    fade_s: 4.0,
                },
                started + Duration::from_millis(generation * 10),
            );
        }
        for _ in 0..10 {
            view.diagnostic_detail = Some(DecisionDetail {
                current: Some(current.id.clone()),
                candidate: Some(current.id.clone()),
                track_generation: 20,
                request_generation: Some(19),
                candidate_recent_repeat: Some(true),
                candidate_rejected: true,
                stage: "online audio identity revalidation",
                reason: "A recently heard recording cannot interrupt the current song",
                ..DecisionDetail::default()
            });
            history.rejected_start(&view, started + Duration::from_millis(300));
        }
        view.diagnostic_detail = None;
        view.adaptive_response = crate::adaptive_music::Status::HoldingPhrase;
        publish(&mut history, &mut view, started + Duration::from_secs(1));
        let event = history.verbose.events.back().unwrap();
        assert_eq!(event.playback_starts.len(), START_BATCH_CAPACITY);
        assert_eq!(event.playback_starts.first().unwrap().track_generation, 5);
        assert_eq!(event.playback_starts.last().unwrap().track_generation, 20);
        assert_eq!(event.playback_starts[0].previous_song_age_ms, 500);
        assert_eq!(event.playback_starts[0].fade_ms, 4000);
        assert_eq!(event.deferred_rejections.len(), DECISION_BATCH_CAPACITY);
        assert!(
            event
                .deferred_rejections
                .iter()
                .all(|detail| detail.candidate_recent_repeat == Some(true))
        );
        assert_eq!(history.verbose.dropped_start_details, 4);
        assert_eq!(history.verbose.dropped_decision_details, 2);
        assert!(event.decision.is_none());
    }

    #[test]
    fn anonymous_recordings_correlate_audio_aliases_and_the_prior_history_baseline() {
        let mut view = logging_view();
        let heard = song("private-heard");
        let alias = song("private-new-copy");
        let analysis: crate::audio_analysis::Analysis = serde_json::from_value(json!({
            "level": crate::audio::AudioLevel::default(),
            "recording": {"version": 1, "words": (0..240_u32).map(|index| index.wrapping_mul(1_234_567)).collect::<Vec<_>>(), "duration": 180.0}
        })).unwrap();
        let db = Arc::make_mut(&mut view.db);
        db.merge(vec![heard.clone(), alias.clone()]);
        db.record_analysis(&heard.id, analysis.clone());
        db.played(&heard.id);
        let mut history = History::default();
        let now = history.started;
        history.configure_verbose(&view, now);
        let baseline = history.verbose.baseline[0].recording.clone();
        let before = history
            .verbose
            .recording(&view.db, Some(&alias.id))
            .unwrap();
        Arc::make_mut(&mut view.db).record_analysis(&alias.id, analysis);
        view.current = Some(alias.id.clone());
        view.tracks_started = 1;
        Arc::make_mut(&mut view.db).played(&alias.id);
        history.track_started(
            &view,
            StartDetail {
                previous: Some(heard.id.clone()),
                previous_age_s: 65.0,
                origin: StartOrigin::Requested,
                fade_s: 4.0,
            },
            now,
        );
        publish(&mut history, &mut view, now);
        let event = history.verbose.events.back().unwrap();
        let started = &event.playback_starts[0];
        let incoming = started.current.as_ref().unwrap();
        let outgoing = started.previous.as_ref().unwrap();
        assert_eq!(incoming.recording.as_deref(), Some(baseline.as_str()));
        assert_eq!(incoming.recording, outgoing.recording);
        assert_ne!(incoming.item, outgoing.item);
        assert_eq!(incoming.item, before.item);
        assert_ne!(incoming.recording, before.recording);
        assert_eq!(
            state(&view)["verbose_logging"]["recent_recordings_at_copy"][0]["recording"],
            baseline
        );
        let mut other = History::default();
        other.configure_verbose(&view, now);
        assert_ne!(
            other
                .verbose
                .recording(&view.db, Some(&alias.id))
                .unwrap()
                .recording,
            incoming.recording
        );
    }

    #[test]
    fn disabling_verbose_clears_history_and_reenabling_uses_new_anonymous_references() {
        let mut view = logging_view();
        let current = song("private-current");
        Arc::make_mut(&mut view.db).merge(vec![current.clone()]);
        view.current = Some(current.id.clone());
        let mut history = History::default();
        let now = history.started;
        publish(&mut history, &mut view, now);
        let old = history
            .verbose
            .recording(&view.db, Some(&current.id))
            .unwrap();
        assert_eq!(history.verbose.events.len(), 1);
        Arc::make_mut(&mut view.db).verbose_logging = false;
        publish(&mut history, &mut view, now + Duration::from_secs(1));
        assert!(!history.verbose.active);
        assert!(history.verbose.events.is_empty());
        assert!(history.verbose.baseline.is_empty());
        assert!(history.pending_starts.is_empty());
        assert!(history.pending_decisions.is_empty());
        let disabled = state(&view);
        assert_eq!(disabled["verbose_logging"]["enabled"], false);
        assert_eq!(disabled["verbose_logging"]["retained_events"], 0);
        assert!(
            !serde_json::to_string(&disabled)
                .unwrap()
                .contains(&old.item)
        );
        Arc::make_mut(&mut view.db).verbose_logging = true;
        publish(&mut history, &mut view, now + Duration::from_secs(2));
        assert_eq!(history.verbose.events.len(), 1);
        assert_ne!(
            history
                .verbose
                .recording(&view.db, Some(&current.id))
                .unwrap(),
            old
        );
    }

    #[test]
    fn verbose_report_excludes_private_metadata_raw_errors_and_source_identifiers() {
        let private = "PRIVATE_VERBOSE_DOCUMENT_USER_ACCOUNT_SECRET";
        let mut view = logging_view();
        let current = song(private);
        let db = Arc::make_mut(&mut view.db);
        db.merge(vec![current]);
        db.played(private);
        db.output_device = Some(private.into());
        db.capture_monitor = Some(private.into());
        view.game = Some(private.into());
        view.message = private.into();
        view.storage_error = private.into();
        view.playback_error = private.into();
        view.output_device_name = private.into();
        view.pinned_source = Some(private.into());
        view.current = Some(private.into());
        view.current_selection_reason = private.into();
        view.loading = Some(private.into());
        view.preparing_local = Some(private.into());
        view.scene_reason = private;
        view.action = Some(crate::action::Reading {
            pace: crate::action::Pace::Action,
            level: 0.784,
            hears: true,
            sees: false,
        });
        view.diagnostic_detail = Some(DecisionDetail {
            current: Some(private.into()),
            candidate: Some(private.into()),
            candidate_recent_repeat: Some(true),
            candidate_rejected: true,
            evidence: Some(Evidence::GameData),
            evidence_fresh: true,
            stage: "candidate selection",
            reason: "A recently heard recording cannot interrupt the current song",
            ..DecisionDetail::default()
        });
        let mut history = History::default();
        let now = history.started;
        publish(&mut history, &mut view, now);
        let text = report(&view);
        assert!(!text.contains(private));
        assert!(!text.contains("/private/music/"));
        assert!(!text.contains("Private title"));
        assert!(!text.contains("Private composer"));
        assert!(!text.contains("rotation_seed"));
        assert!(!text.contains("fingerprint"));
        let data: Value = serde_json::from_str(&text).unwrap();
        assert_eq!(data["report_version"], 3);
        assert_eq!(data["reading"]["game_activity"]["percent"], 78);
        assert_eq!(data["reading"]["game_activity"]["hears"], true);
        assert_eq!(data["verbose_logging"]["enabled"], true);
        assert_eq!(
            data["verbose_logging"]["events"][0]["decision"]["candidate_recent_repeat"],
            true
        );
        assert!(
            data["verbose_logging"]["events"][0]["current"]["recording"]
                .as_str()
                .unwrap()
                .starts_with("recording-")
        );
    }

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
        Arc::make_mut(&mut view.db)
            .blocked_words
            .insert(private.into());
        Arc::make_mut(&mut view.db)
            .blocked_channels
            .insert(private.into(), private.into());
        Arc::make_mut(&mut view.db)
            .unsuitable
            .insert(private.into(), private.into());
        view.found = Arc::new(crate::engine::Found {
            query: private.into(),
            songs: vec![song(private)],
            error: private.into(),
        });
        view.playlist_error = private.into();
        let db = Arc::make_mut(&mut view.db);
        db.merge(vec![song(private)]);
        db.save_playlist(private.into(), private.into(), vec![private.into()]);
        db.only_playlist = Some(private.into());
        db.refresh();
        let mut history = History::default();
        view.diagnostic_events = history.observe(&view);
        let text = report(&view);
        assert!(!text.contains(private));
        let playlists = state(&view)["playlists"].clone();
        assert_eq!(playlists["saved"], 1);
        assert_eq!(playlists["last_link_failed"], true);
        assert_eq!(playlists["plays_alone"]["order"], "Game");
        assert_eq!(playlists["plays_alone"]["checked"], 1);
        assert!(text.contains("\"blocked_word_count\": 1"));
        let report = serde_json::from_str::<Value>(&text).unwrap();
        assert_eq!(report["app_version"], crate::DISPLAY_VERSION);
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
