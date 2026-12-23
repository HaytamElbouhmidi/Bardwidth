//! Bardwidth v0.23.0 | Musical continuity across brief game-state changes.

use crate::{
    profile::{Situation, SituationRule},
    scenes::{Detection, Evidence},
};
use std::time::{Duration, Instant};

const MAX_OBSERVATION_GAP: Duration = Duration::from_secs(3);
const QUIET_RELEASE: Duration = Duration::from_secs(30);
const ENTRY_WINDOW: Duration = Duration::from_secs(20);

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Status {
    #[default]
    Idle,
    Disabled,
    Paused,
    ManualSong,
    ExplicitNext,
    RelatedMusic,
    AwaitingCue,
    Confirming,
    HoldingPhrase,
    WaitingForQuiet,
    CurrentFits,
    FindingMatch,
    Preparing,
    Switching,
}

impl Status {
    pub fn label(self) -> &'static str {
        match self {
            Self::Idle => "Ready to follow the game",
            Self::Disabled => "Automatic music changes are off",
            Self::Paused => "Music is paused",
            Self::ManualSong => "Playing your chosen song",
            Self::ExplicitNext => "Your Play next request takes priority",
            Self::RelatedMusic => "Following the current song's style",
            Self::AwaitingCue => "Waiting for a fresh game reading",
            Self::Confirming => "Checking that the new situation lasts",
            Self::HoldingPhrase => "Letting the current song develop",
            Self::WaitingForQuiet => "Keeping the music through a brief lull",
            Self::CurrentFits => "The current song fits this scene",
            Self::FindingMatch => "Looking for fresh music that fits better",
            Self::Preparing => "Preparing music for the current scene",
            Self::Switching => "Fading into music for the current scene",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Response {
    pub minimum_play: f32,
    pub minimum_hold: f32,
    pub fade: f32,
}

#[derive(Clone, Copy, Debug, PartialEq, serde::Serialize)]
pub struct Timing {
    pub minimum_listening_ms: u64,
    pub minimum_confirmation_ms: u64,
    pub confirmed_for_ms: u64,
    pub quiet_release_remaining_ms: u64,
    pub phase_entry: bool,
    pub fade_ms: u64,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum Phase {
    #[default]
    Unknown,
    Staging,
    Gameplay,
    Outcome,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum TargetKind {
    Staging,
    Pressure,
    Respawn,
    Recovery,
    Outcome,
    Scene(Situation),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Target {
    kind: TargetKind,
    rule: SituationRule,
}

impl Target {
    fn new(scene: Situation, rule: SituationRule) -> Self {
        Self {
            kind: if is_match_staging(scene) {
                TargetKind::Staging
            } else if is_pressure(scene) {
                TargetKind::Pressure
            } else if matches!(
                scene,
                Situation::Death | Situation::Respawning | Situation::Downed
            ) {
                TargetKind::Respawn
            } else if scene == Situation::Recovery {
                TargetKind::Recovery
            } else if scene.is_outcome() {
                TargetKind::Outcome
            } else {
                TargetKind::Scene(scene)
            },
            rule,
        }
    }
}

/// Audio decisions retain their own continuity. This never extends a live scene cue.
#[derive(Default)]
pub struct Continuity {
    phase: Phase,
    entry_pending: Option<Phase>,
    entry_started: Option<Instant>,
    candidate: Option<(Target, Instant)>,
    last_observed: Option<Instant>,
    last_pressure: Option<Instant>,
}

impl Continuity {
    pub fn observe(
        &mut self,
        scene: Situation,
        rule: SituationRule,
        evidence: Evidence,
        recent_staging: bool,
        now: Instant,
    ) {
        if response(scene, evidence, false, 4.0).is_none() {
            self.clear_candidate();
            return;
        }
        let target = Target::new(scene, rule);
        let gap = self
            .last_observed
            .is_some_and(|last| now.saturating_duration_since(last) >= MAX_OBSERVATION_GAP);
        if gap
            || self
                .candidate
                .is_none_or(|(previous, _)| previous != target)
        {
            self.candidate = Some((target, now));
        }
        self.last_observed = Some(now);
        if self
            .entry_started
            .is_some_and(|started| now.saturating_duration_since(started) >= ENTRY_WINDOW)
        {
            self.entry_pending = None;
            self.entry_started = None;
        }
        if is_pressure(scene) && evidence.confirmed() {
            self.last_pressure = Some(now);
        }

        if scene.is_outcome() && evidence.confirmed() {
            self.phase = Phase::Outcome;
            self.entry_pending = None;
            self.entry_started = None;
        } else if is_match_staging(scene) && scene != Situation::Reconnecting {
            if evidence.confirmed()
                && self.phase != Phase::Staging
                && self.candidate_age(scene, rule, now) >= Duration::from_secs(2)
            {
                self.phase = Phase::Staging;
                self.entry_pending = Some(Phase::Staging);
                self.entry_started = Some(now);
                self.last_pressure = None;
            }
        } else if is_match_scene(scene) && self.phase != Phase::Gameplay {
            let entry = self.phase == Phase::Staging
                || recent_staging
                || matches!(evidence, Evidence::GameData | Evidence::GameBaseline);
            self.phase = Phase::Gameplay;
            self.entry_pending = entry.then_some(Phase::Gameplay);
            self.entry_started = entry.then_some(now);
        }
    }

    pub fn clear_candidate(&mut self) {
        self.candidate = None;
        self.last_observed = None;
    }

    pub fn new_match(&mut self) {
        *self = Self::default();
    }

    pub fn track_started(&mut self, scene: Option<Situation>) {
        if let Some(scene) = scene {
            if is_match_staging(scene) && scene != Situation::Reconnecting {
                self.phase = Phase::Staging;
            } else if is_match_scene(scene) {
                self.phase = Phase::Gameplay;
            } else if scene.is_outcome() {
                self.phase = Phase::Outcome;
            }
        }
        self.entry_pending = None;
        self.entry_started = None;
    }

    pub fn entering_match(&self, scene: Situation) -> bool {
        self.entry_pending == Some(Phase::Gameplay) && is_gameplay(scene)
    }

    pub fn starts_new_phase(&self, scene: Situation) -> bool {
        self.entering_match(scene)
            || self.entry_pending == Some(Phase::Staging)
                && is_match_staging(scene)
                && scene != Situation::Reconnecting
    }

    fn candidate_age(&self, scene: Situation, rule: SituationRule, now: Instant) -> Duration {
        self.candidate
            .filter(|(target, _)| *target == Target::new(scene, rule))
            .map_or(Duration::ZERO, |(_, since)| {
                now.saturating_duration_since(since)
            })
    }

    pub fn waiting(
        &self,
        reading: Detection,
        rule: SituationRule,
        response: Response,
        played_seconds: f32,
        now: Instant,
    ) -> Option<Status> {
        let scene = reading.situation;
        if !played_seconds.is_finite() || played_seconds < response.minimum_play {
            return Some(Status::HoldingPhrase);
        }
        if !self.quiet_remaining(reading, now).is_zero() {
            return Some(Status::WaitingForQuiet);
        }
        if self.candidate_age(scene, rule, now).as_secs_f32() < response.minimum_hold {
            return Some(Status::Confirming);
        }
        None
    }

    fn quiet_remaining(&self, reading: Detection, now: Instant) -> Duration {
        let scene = reading.situation;
        let baseline = matches!(reading.evidence, Evidence::Action | Evidence::GameBaseline)
            || !scene.is_lifecycle() && !is_pressure(scene) && !scene.is_preparation();
        if self.starts_new_phase(scene) || !baseline {
            return Duration::ZERO;
        }
        self.last_pressure.map_or(Duration::ZERO, |last| {
            QUIET_RELEASE.saturating_sub(now.saturating_duration_since(last))
        })
    }

    pub fn diagnostic_timing(
        &self,
        reading: Detection,
        rule: SituationRule,
        response: Response,
        now: Instant,
    ) -> Timing {
        Timing {
            minimum_listening_ms: (response.minimum_play * 1000.0) as u64,
            minimum_confirmation_ms: (response.minimum_hold * 1000.0) as u64,
            confirmed_for_ms: self.candidate_age(reading.situation, rule, now).as_millis() as u64,
            quiet_release_remaining_ms: self.quiet_remaining(reading, now).as_millis() as u64,
            phase_entry: self.starts_new_phase(reading.situation),
            fade_ms: (response.fade * 1000.0) as u64,
        }
    }
}

pub fn is_match_staging(scene: Situation) -> bool {
    matches!(
        scene,
        Situation::Waiting
            | Situation::ReadyCheck
            | Situation::Selection
            | Situation::Preparation
            | Situation::Loading
            | Situation::Reconnecting
    )
}

pub fn is_gameplay(scene: Situation) -> bool {
    !scene.is_lifecycle() && !matches!(scene, Situation::Recovery)
        || matches!(scene, Situation::Planning | Situation::Crafting)
}

fn is_match_scene(scene: Situation) -> bool {
    is_gameplay(scene)
        || matches!(
            scene,
            Situation::Downed
                | Situation::Death
                | Situation::Respawning
                | Situation::Recovery
                | Situation::Spectating
        )
}

fn is_pressure(scene: Situation) -> bool {
    matches!(
        scene,
        Situation::Combat
            | Situation::Boss
            | Situation::LowHealth
            | Situation::ObjectiveDefense
            | Situation::RacePressure
    )
}

pub fn response(
    scene: Situation,
    evidence: Evidence,
    new_phase: bool,
    preferred_fade: f32,
) -> Option<Response> {
    if matches!(evidence, Evidence::Held | Evidence::Fixed) || scene.is_narrative() {
        return None;
    }
    let fade = if preferred_fade.is_finite() {
        preferred_fade.clamp(0.5, 12.0)
    } else {
        4.0
    };
    let (minimum_play, minimum_hold) = if new_phase {
        (5.0_f32.max(fade + 3.0), 0.5)
    } else if evidence == Evidence::GameBaseline {
        (60.0, 20.0)
    } else if is_pressure(scene) || scene.is_outcome() {
        // The pace of a game was already confirmed before it reached this point.
        let hold = match evidence {
            Evidence::Hud => 2.0,
            Evidence::Action => 0.0,
            _ => 1.0,
        };
        (25.0, hold)
    } else if evidence == Evidence::Action {
        (45.0, 6.0)
    } else if scene.is_preparation() {
        (45.0, 8.0)
    } else {
        (45.0, 10.0)
    };
    Some(Response {
        minimum_play,
        minimum_hold,
        fade,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::profile::{GameGenre, Mood};

    fn rule(scene: Situation) -> SituationRule {
        scene.default_rule(GameGenre::Moba)
    }

    fn reading(situation: Situation, evidence: Evidence) -> Detection {
        Detection {
            situation,
            evidence,
        }
    }

    #[test]
    fn automatic_changes_keep_phrases_and_honor_the_selected_fade() {
        for fade in [0.5, 4.0, 8.0, 12.0] {
            for (scene, minimum) in [
                (Situation::Combat, 25.0),
                (Situation::LowHealth, 25.0),
                (Situation::Death, 45.0),
                (Situation::Respawning, 45.0),
                (Situation::Recovery, 45.0),
                (Situation::Planning, 45.0),
            ] {
                let timing = response(scene, Evidence::GameData, false, fade).unwrap();
                assert_eq!(timing.minimum_play, minimum, "{scene:?}");
                assert_eq!(timing.fade, fade, "{scene:?}");
            }
        }
    }

    #[test]
    fn quiet_baselines_need_continuous_observations_and_a_pressure_release() {
        let start = Instant::now();
        let mut continuity = Continuity::default();
        continuity.track_started(Some(Situation::Combat));
        continuity.observe(
            Situation::Combat,
            rule(Situation::Combat),
            Evidence::GameData,
            false,
            start,
        );
        let scene = Situation::Traversal;
        let timing = response(scene, Evidence::GameBaseline, false, 4.0).unwrap();
        for second in 1..30 {
            let now = start + Duration::from_secs(second);
            continuity.observe(scene, rule(scene), Evidence::GameBaseline, false, now);
            assert!(
                continuity
                    .waiting(
                        reading(scene, Evidence::GameBaseline),
                        rule(scene),
                        timing,
                        100.0,
                        now
                    )
                    .is_some()
            );
        }
        let now = start + Duration::from_secs(30);
        continuity.observe(scene, rule(scene), Evidence::GameBaseline, false, now);
        assert!(
            continuity
                .waiting(
                    reading(scene, Evidence::GameBaseline),
                    rule(scene),
                    timing,
                    100.0,
                    now
                )
                .is_none()
        );
        continuity.clear_candidate();
        let now = now + Duration::from_secs(20);
        continuity.observe(scene, rule(scene), Evidence::GameBaseline, false, now);
        assert_eq!(
            continuity.waiting(
                reading(scene, Evidence::GameBaseline),
                rule(scene),
                timing,
                100.0,
                now
            ),
            Some(Status::Confirming)
        );
    }

    #[test]
    fn brief_combat_baseline_alternation_never_releases_the_music() {
        let start = Instant::now();
        let mut continuity = Continuity::default();
        continuity.track_started(Some(Situation::Combat));
        for second in 0..180 {
            let now = start + Duration::from_secs(second);
            let scene = if second % 12 < 2 {
                Situation::Combat
            } else {
                Situation::Traversal
            };
            let evidence = if scene == Situation::Combat {
                Evidence::GameData
            } else {
                Evidence::GameBaseline
            };
            continuity.observe(scene, rule(scene), evidence, false, now);
            if scene == Situation::Traversal {
                let timing = response(scene, evidence, false, 4.0).unwrap();
                assert!(
                    continuity
                        .waiting(reading(scene, evidence), rule(scene), timing, 180.0, now)
                        .is_some()
                );
            }
        }
    }

    #[test]
    fn death_and_recovery_do_not_rearm_match_entry() {
        let start = Instant::now();
        let mut continuity = Continuity::default();
        continuity.observe(
            Situation::Traversal,
            rule(Situation::Traversal),
            Evidence::GameBaseline,
            false,
            start,
        );
        assert!(continuity.entering_match(Situation::Traversal));
        continuity.track_started(Some(Situation::Traversal));
        for (second, scene) in [
            (1, Situation::Combat),
            (2, Situation::Death),
            (3, Situation::Respawning),
            (8, Situation::Recovery),
            (10, Situation::Traversal),
        ] {
            continuity.observe(
                scene,
                rule(scene),
                Evidence::GameData,
                false,
                start + Duration::from_secs(second),
            );
            assert!(!continuity.starts_new_phase(scene));
        }
    }

    #[test]
    fn finished_matches_and_confirmed_new_queues_can_enter_the_next_match() {
        let start = Instant::now();
        let mut continuity = Continuity::default();
        continuity.track_started(Some(Situation::Combat));
        continuity.observe(
            Situation::Victory,
            rule(Situation::Victory),
            Evidence::Text,
            false,
            start,
        );
        for second in 1..=3 {
            continuity.observe(
                Situation::Waiting,
                rule(Situation::Waiting),
                Evidence::Text,
                false,
                start + Duration::from_secs(second),
            );
        }
        assert!(continuity.starts_new_phase(Situation::Waiting));
        continuity.track_started(Some(Situation::Waiting));
        continuity.observe(
            Situation::Traversal,
            rule(Situation::Traversal),
            Evidence::Action,
            true,
            start + Duration::from_secs(4),
        );
        assert!(continuity.entering_match(Situation::Traversal));
        let timing = response(Situation::Traversal, Evidence::Action, true, 4.0).unwrap();
        assert_eq!(timing.minimum_play, 7.0);
        continuity.track_started(Some(Situation::Traversal));
        assert!(!continuity.entering_match(Situation::Traversal));
        continuity.new_match();
        continuity.observe(
            Situation::Traversal,
            rule(Situation::Traversal),
            Evidence::GameBaseline,
            false,
            start + Duration::from_secs(5),
        );
        assert!(continuity.entering_match(Situation::Traversal));
    }

    #[test]
    fn pressure_labels_with_the_same_music_share_confirmation() {
        let start = Instant::now();
        let mut continuity = Continuity::default();
        continuity.track_started(Some(Situation::Combat));
        continuity.observe(
            Situation::Combat,
            rule(Situation::Combat),
            Evidence::GameData,
            false,
            start,
        );
        let now = start + Duration::from_secs(1);
        continuity.observe(
            Situation::LowHealth,
            rule(Situation::LowHealth),
            Evidence::GameData,
            false,
            now,
        );
        let timing = response(Situation::LowHealth, Evidence::GameData, false, 4.0).unwrap();
        assert!(
            continuity
                .waiting(
                    reading(Situation::LowHealth, Evidence::GameData),
                    rule(Situation::LowHealth),
                    timing,
                    26.0,
                    now
                )
                .is_none()
        );
        let different = SituationRule {
            energy: 2,
            mood: Mood::Epic,
        };
        continuity.observe(
            Situation::LowHealth,
            different,
            Evidence::GameData,
            false,
            now,
        );
        assert_eq!(
            continuity.waiting(
                reading(Situation::LowHealth, Evidence::GameData),
                different,
                timing,
                26.0,
                now
            ),
            Some(Status::Confirming)
        );
    }

    #[test]
    fn an_unused_entry_exception_expires_and_capture_gaps_do_not_rearm_it() {
        let start = Instant::now();
        let scene = Situation::Traversal;
        let mut continuity = Continuity::default();
        continuity.observe(scene, rule(scene), Evidence::GameBaseline, false, start);
        assert!(continuity.entering_match(scene));
        for second in 1..=20 {
            continuity.observe(
                scene,
                rule(scene),
                Evidence::GameBaseline,
                false,
                start + Duration::from_secs(second),
            );
        }
        assert!(!continuity.entering_match(scene));
        continuity.clear_candidate();
        continuity.observe(
            scene,
            rule(scene),
            Evidence::GameBaseline,
            false,
            start + Duration::from_secs(40),
        );
        assert!(!continuity.entering_match(scene));
    }

    #[test]
    fn stale_or_narrative_evidence_does_not_start_a_music_change() {
        for evidence in [Evidence::Held, Evidence::Fixed] {
            assert!(response(Situation::Combat, evidence, false, 4.0).is_none());
        }
        for scene in [Situation::Dialogue, Situation::Cinematic] {
            assert!(response(scene, Evidence::Text, false, 4.0).is_none());
        }
    }
}
