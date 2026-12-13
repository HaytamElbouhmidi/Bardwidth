//! Bardwidth v0.15.0 | Automatic playback responses with explicit resume ownership.
use crate::{profile::Situation, system_context::Snapshot};
use serde::{Deserialize, Serialize};
use std::time::{Duration, Instant};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub enum Action {
    Keep,
    #[default]
    Lower,
    Pause,
}

impl Action {
    pub const ALL: [Self; 3] = [Self::Keep, Self::Lower, Self::Pause];

    pub fn label(self) -> &'static str {
        match self {
            Self::Keep => "Keep playing",
            Self::Lower => "Lower music",
            Self::Pause => "Pause music",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Preferences {
    pub speech: Action,
    pub other_audio: Action,
    pub lowered_volume: f32,
    pub pause_on_lock: bool,
    pub resume_after_unlock: bool,
    pub idle_after_minutes: u16,
    pub allow_default_fallback: bool,
    pub resume_when_device_returns: bool,
    pub context_continuity: bool,
}

impl Default for Preferences {
    fn default() -> Self {
        Self {
            speech: Action::Lower,
            other_audio: Action::Lower,
            lowered_volume: 0.25,
            pause_on_lock: true,
            resume_after_unlock: false,
            idle_after_minutes: 0,
            allow_default_fallback: false,
            resume_when_device_returns: true,
            context_continuity: true,
        }
    }
}

impl Preferences {
    pub fn normalize(&mut self) {
        self.lowered_volume = if self.lowered_volume.is_finite() {
            self.lowered_volume.clamp(0.05, 0.8)
        } else {
            0.25
        };
        self.idle_after_minutes = self.idle_after_minutes.min(120);
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Reason {
    #[default]
    None,
    OtherAudio,
    Communications,
    Dialogue,
    Cinematic,
    Idle,
    Locked,
    Suspended,
    ResumeRequired,
    DeviceUnavailable,
    DeviceReturned,
}

impl Reason {
    fn can_override(self) -> bool {
        matches!(
            self,
            Self::OtherAudio | Self::Communications | Self::Dialogue | Self::Cinematic | Self::Idle
        )
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Decision {
    pub action: Action,
    pub reason: Reason,
    pub gain: f32,
    pub uncertain: bool,
}

impl Default for Decision {
    fn default() -> Self {
        Self {
            action: Action::Keep,
            reason: Reason::None,
            gain: 1.0,
            uncertain: false,
        }
    }
}

impl Decision {
    pub fn paused(self) -> bool {
        self.action == Action::Pause
    }

    pub fn label(self) -> &'static str {
        if self.uncertain && self.action == Action::Pause {
            return match self.reason {
                Reason::Communications => "Call activity is unavailable. Press Play to resume",
                Reason::OtherAudio => "Audio activity is unavailable. Press Play to resume",
                _ => "Activity is unavailable. Press Play to resume",
            };
        }
        match (self.reason, self.action) {
            (Reason::None, _) | (_, Action::Keep) => "",
            (Reason::OtherAudio, Action::Lower) => "Music lowered while another app plays audio",
            (Reason::OtherAudio, _) => "Music paused while another app plays audio",
            (Reason::Communications, Action::Lower) => "Music lowered during a call",
            (Reason::Communications, _) => "Music paused during a call",
            (Reason::Dialogue, Action::Lower) => "Music lowered during dialogue",
            (Reason::Dialogue, _) => "Music paused during dialogue",
            (Reason::Cinematic, Action::Lower) => "Music lowered during a cinematic",
            (Reason::Cinematic, _) => "Music paused during a cinematic",
            (Reason::Idle, _) => "Music paused after the chosen idle time",
            (Reason::Locked, _) => "Music paused while the computer is locked",
            (Reason::Suspended, _) => "Music paused while the computer sleeps",
            (Reason::ResumeRequired, _) => "Press Play to resume after unlocking or waking",
            (Reason::DeviceUnavailable, _) => "Waiting for the selected audio device",
            (Reason::DeviceReturned, _) => "Audio device is ready. Press Play to resume",
        }
    }
}

#[derive(Default)]
pub struct Controller {
    locked: bool,
    suspended: bool,
    suspend_generation: u64,
    resume_generation: u64,
    session_resume: bool,
    device_resume: bool,
    was_device_missing: bool,
    override_reason: Option<Reason>,
    soft_pause_reason: Option<Reason>,
    last_soft: Option<(Reason, Action, Instant)>,
    call_pause_seen: bool,
    audio_pause_seen: bool,
    current: Decision,
}

impl Controller {
    pub fn capture_allowed(&self) -> bool {
        !self.locked && !self.suspended
    }

    /// A Play click can resume an automatic hold without changing saved preferences.
    pub fn request_play(&mut self) {
        self.session_resume = false;
        self.device_resume = false;
        self.override_reason = if self.current.paused() && self.current.reason.can_override() {
            Some(self.current.reason)
        } else {
            self.soft_pause_reason
        };
    }

    pub fn observe(
        &mut self,
        now: Instant,
        preferences: &Preferences,
        snapshot: &Snapshot,
        scene: Option<Situation>,
        device_missing: bool,
        engaged: bool,
    ) -> Decision {
        if let Some(locked) = snapshot.locked {
            self.locked = locked;
        }
        if let Some(suspended) = snapshot.suspended {
            self.suspended = suspended;
        }
        let suspended_event = snapshot.suspend_generation > self.suspend_generation;
        let resumed_event = snapshot.resume_generation > self.resume_generation;
        self.suspend_generation = self.suspend_generation.max(snapshot.suspend_generation);
        self.resume_generation = self.resume_generation.max(snapshot.resume_generation);
        if suspended_event && !resumed_event {
            self.suspended = true;
        }
        if resumed_event && snapshot.suspended != Some(true) {
            self.suspended = false;
        }
        if engaged
            && !preferences.resume_after_unlock
            && (self.suspended
                || suspended_event
                || resumed_event
                || (preferences.pause_on_lock && self.locked))
        {
            self.session_resume = true;
        }
        if preferences.resume_after_unlock {
            self.session_resume = false;
        }
        if engaged
            && self.was_device_missing
            && !device_missing
            && !preferences.resume_when_device_returns
        {
            self.device_resume = true;
        }
        if preferences.resume_when_device_returns {
            self.device_resume = false;
        }
        self.was_device_missing = device_missing;

        self.call_pause_seen = preferences.speech == Action::Pause
            && snapshot
                .communications_active
                .unwrap_or(self.call_pause_seen);
        self.audio_pause_seen = preferences.other_audio == Action::Pause
            && snapshot.other_audio_active.unwrap_or(self.audio_pause_seen);
        let uncertain_call = self.call_pause_seen && snapshot.communications_active.is_none();
        let uncertain_audio = self.audio_pause_seen && snapshot.other_audio_active.is_none();
        let mut soft = if snapshot.communications_active == Some(true) || uncertain_call {
            Some((Reason::Communications, preferences.speech))
        } else if scene == Some(Situation::Dialogue) {
            Some((Reason::Dialogue, preferences.speech))
        } else if scene == Some(Situation::Cinematic) {
            Some((Reason::Cinematic, preferences.speech))
        } else if snapshot.other_audio_active == Some(true) || uncertain_audio {
            Some((Reason::OtherAudio, preferences.other_audio))
        } else {
            None
        };
        if let Some((reason, action)) = soft {
            self.last_soft = Some((reason, action, now));
        } else if let Some((reason, action, observed)) = self.last_soft
            && now.saturating_duration_since(observed) < Duration::from_millis(750)
        {
            soft = Some((reason, action));
        } else {
            self.last_soft = None;
        }
        if preferences.idle_after_minutes > 0
            && snapshot
                .idle_seconds
                .is_some_and(|seconds| seconds >= u64::from(preferences.idle_after_minutes) * 60)
            && soft.is_none_or(|(_, action)| action < Action::Pause)
        {
            soft = Some((Reason::Idle, Action::Pause));
        }
        if self
            .override_reason
            .is_some_and(|reason| soft.is_none_or(|value| value.0 != reason))
        {
            self.override_reason = None;
        }
        self.soft_pause_reason = soft.and_then(|(reason, action)| {
            (action == Action::Pause && reason.can_override()).then_some(reason)
        });
        let (reason, action) = if self.suspended {
            (Reason::Suspended, Action::Pause)
        } else if preferences.pause_on_lock && self.locked {
            (Reason::Locked, Action::Pause)
        } else if device_missing {
            (Reason::DeviceUnavailable, Action::Pause)
        } else if self.session_resume {
            (Reason::ResumeRequired, Action::Pause)
        } else if self.device_resume {
            (Reason::DeviceReturned, Action::Pause)
        } else if let Some((reason, action)) = soft
            && self.override_reason != Some(reason)
        {
            (reason, action)
        } else {
            (Reason::None, Action::Keep)
        };
        self.current = Decision {
            action,
            reason,
            gain: if action == Action::Lower {
                preferences.lowered_volume
            } else {
                1.0
            },
            uncertain: (reason == Reason::Communications && uncertain_call)
                || (reason == Reason::OtherAudio && uncertain_audio),
        };
        self.current
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn choosing_a_song_does_not_override_the_lower_volume_preference() {
        let now = Instant::now();
        let mut controller = Controller::default();
        let preferences = Preferences::default();
        let snapshot = Snapshot {
            communications_active: Some(true),
            ..Snapshot::default()
        };
        assert_eq!(
            controller
                .observe(now, &preferences, &snapshot, None, false, true)
                .gain,
            0.25
        );
        controller.request_play();
        assert_eq!(
            controller
                .observe(now, &preferences, &snapshot, None, false, true)
                .gain,
            0.25
        );
    }

    #[test]
    fn one_explicit_play_can_release_session_and_current_call_holds_together() {
        let now = Instant::now();
        let mut controller = Controller::default();
        let preferences = Preferences {
            speech: Action::Pause,
            ..Preferences::default()
        };
        let mut snapshot = Snapshot {
            locked: Some(true),
            communications_active: Some(true),
            ..Snapshot::default()
        };
        assert!(
            controller
                .observe(now, &preferences, &snapshot, None, false, true)
                .paused()
        );
        snapshot.locked = Some(false);
        assert_eq!(
            controller
                .observe(now, &preferences, &snapshot, None, false, true)
                .reason,
            Reason::ResumeRequired
        );
        controller.request_play();
        assert!(
            !controller
                .observe(now, &preferences, &snapshot, None, false, true)
                .paused()
        );
    }

    #[test]
    fn losing_an_observed_audio_pause_signal_does_not_silently_resume() {
        for reason in [Reason::Communications, Reason::OtherAudio] {
            let now = Instant::now();
            let mut controller = Controller::default();
            let preferences = Preferences {
                speech: Action::Pause,
                other_audio: Action::Pause,
                ..Preferences::default()
            };
            let mut snapshot = Snapshot::default();
            if reason == Reason::Communications {
                snapshot.communications_active = Some(true);
            } else {
                snapshot.other_audio_active = Some(true);
            }
            assert!(
                controller
                    .observe(now, &preferences, &snapshot, None, false, true)
                    .paused()
            );
            snapshot.communications_active = None;
            snapshot.other_audio_active = None;
            let uncertain = controller.observe(
                now + Duration::from_secs(4),
                &preferences,
                &snapshot,
                None,
                false,
                true,
            );
            assert!(uncertain.paused());
            assert!(uncertain.uncertain);
            assert_eq!(uncertain.reason, reason);
            controller.request_play();
            assert!(
                !controller
                    .observe(
                        now + Duration::from_secs(5),
                        &preferences,
                        &snapshot,
                        None,
                        false,
                        true
                    )
                    .paused()
            );
        }
    }

    #[test]
    fn unavailable_snapshots_cannot_replay_an_acknowledged_resume_generation() {
        let now = Instant::now();
        let mut controller = Controller::default();
        let preferences = Preferences::default();
        let snapshot = Snapshot {
            suspend_generation: 1,
            resume_generation: 1,
            ..Snapshot::default()
        };
        assert!(
            controller
                .observe(now, &preferences, &snapshot, None, false, true)
                .paused()
        );
        controller.request_play();
        assert!(
            !controller
                .observe(now, &preferences, &Snapshot::default(), None, false, true)
                .paused()
        );
        assert!(
            !controller
                .observe(now, &preferences, &snapshot, None, false, true)
                .paused()
        );
    }

    #[test]
    fn capture_stays_restricted_when_a_locked_session_signal_becomes_unavailable() {
        let now = Instant::now();
        let mut controller = Controller::default();
        let preferences = Preferences {
            pause_on_lock: false,
            ..Preferences::default()
        };
        let mut snapshot = Snapshot {
            locked: Some(true),
            ..Snapshot::default()
        };
        assert!(
            !controller
                .observe(now, &preferences, &snapshot, None, false, true)
                .paused()
        );
        assert!(!controller.capture_allowed());
        snapshot.locked = None;
        controller.observe(now, &preferences, &snapshot, None, false, true);
        assert!(!controller.capture_allowed());
        snapshot.locked = Some(false);
        controller.observe(now, &preferences, &snapshot, None, false, true);
        assert!(controller.capture_allowed());
        snapshot.suspend_generation = 1;
        controller.observe(now, &preferences, &snapshot, None, false, true);
        assert!(!controller.capture_allowed());
        snapshot.resume_generation = 1;
        controller.observe(now, &preferences, &snapshot, None, false, true);
        assert!(controller.capture_allowed());
    }

    #[test]
    fn missing_system_signals_do_not_imply_a_call_or_idle_computer() {
        let mut controller = Controller::default();
        let preferences = Preferences {
            idle_after_minutes: 1,
            ..Preferences::default()
        };
        assert_eq!(
            controller.observe(
                Instant::now(),
                &preferences,
                &Snapshot::default(),
                None,
                false,
                true
            ),
            Decision::default()
        );
    }

    #[test]
    fn unlocking_requires_play_by_default_and_unknown_lock_state_cannot_resume() {
        let now = Instant::now();
        let mut controller = Controller::default();
        let preferences = Preferences::default();
        let mut snapshot = Snapshot {
            locked: Some(true),
            ..Snapshot::default()
        };
        assert_eq!(
            controller
                .observe(now, &preferences, &snapshot, None, false, true)
                .reason,
            Reason::Locked
        );
        snapshot.locked = None;
        assert!(
            controller
                .observe(now, &preferences, &snapshot, None, false, true)
                .paused()
        );
        snapshot.locked = Some(false);
        assert_eq!(
            controller
                .observe(now, &preferences, &snapshot, None, false, true)
                .reason,
            Reason::ResumeRequired
        );
        controller.request_play();
        assert_eq!(
            controller.observe(now, &preferences, &snapshot, None, false, true),
            Decision::default()
        );
    }

    #[test]
    fn user_can_resume_a_current_call_but_a_later_call_has_its_own_policy() {
        let now = Instant::now();
        let mut controller = Controller::default();
        let preferences = Preferences {
            speech: Action::Pause,
            ..Preferences::default()
        };
        let mut snapshot = Snapshot {
            communications_active: Some(true),
            ..Snapshot::default()
        };
        assert!(
            controller
                .observe(now, &preferences, &snapshot, None, false, true)
                .paused()
        );
        controller.request_play();
        assert!(
            !controller
                .observe(now, &preferences, &snapshot, None, false, true)
                .paused()
        );
        snapshot.communications_active = Some(false);
        controller.observe(
            now + Duration::from_secs(1),
            &preferences,
            &snapshot,
            None,
            false,
            true,
        );
        snapshot.communications_active = Some(true);
        assert!(
            controller
                .observe(
                    now + Duration::from_secs(2),
                    &preferences,
                    &snapshot,
                    None,
                    false,
                    true
                )
                .paused()
        );
    }

    #[test]
    fn dialogue_ducks_without_os_audio_and_short_reading_gaps_do_not_pump_gain() {
        let now = Instant::now();
        let mut controller = Controller::default();
        let preferences = Preferences::default();
        let snapshot = Snapshot::default();
        assert_eq!(
            controller
                .observe(
                    now,
                    &preferences,
                    &snapshot,
                    Some(Situation::Dialogue),
                    false,
                    true
                )
                .gain,
            0.25
        );
        assert_eq!(
            controller
                .observe(
                    now + Duration::from_millis(300),
                    &preferences,
                    &snapshot,
                    None,
                    false,
                    true
                )
                .gain,
            0.25
        );
        assert_eq!(
            controller
                .observe(
                    now + Duration::from_secs(1),
                    &preferences,
                    &snapshot,
                    None,
                    false,
                    true
                )
                .gain,
            1.0
        );
    }

    #[test]
    fn device_recovery_honors_manual_resume_preference() {
        let now = Instant::now();
        let mut controller = Controller::default();
        let preferences = Preferences {
            resume_when_device_returns: false,
            ..Preferences::default()
        };
        let snapshot = Snapshot::default();
        assert_eq!(
            controller
                .observe(now, &preferences, &snapshot, None, true, true)
                .reason,
            Reason::DeviceUnavailable
        );
        assert_eq!(
            controller
                .observe(now, &preferences, &snapshot, None, false, true)
                .reason,
            Reason::DeviceReturned
        );
        controller.request_play();
        assert!(
            !controller
                .observe(now, &preferences, &snapshot, None, false, true)
                .paused()
        );
    }

    #[test]
    fn resume_event_requires_play_even_if_sleep_happened_between_polls() {
        let mut controller = Controller::default();
        let snapshot = Snapshot {
            suspend_generation: 1,
            resume_generation: 1,
            ..Snapshot::default()
        };
        assert_eq!(
            controller
                .observe(
                    Instant::now(),
                    &Preferences::default(),
                    &snapshot,
                    None,
                    false,
                    true
                )
                .reason,
            Reason::ResumeRequired
        );
    }
}
