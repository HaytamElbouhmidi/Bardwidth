//! Bardwidth v0.20.1 | Prompt scene changes with sustained musical continuity.

use crate::{
    profile::Situation,
    scenes::{Detection, Evidence},
};
use std::time::{Duration, Instant};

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
            Self::Confirming => "Checking the change before fading",
            Self::HoldingPhrase => "Keeping the music steady through brief changes",
            Self::CurrentFits => "The current song fits this scene",
            Self::FindingMatch => "Looking for music that fits better",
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

pub fn is_in_match(scene: Situation) -> bool {
    is_gameplay(scene)
        || matches!(
            scene,
            Situation::Downed
                | Situation::Death
                | Situation::Respawning
                | Situation::Spectating
                | Situation::Recovery
        )
}

fn pressure(scene: Situation) -> bool {
    matches!(
        scene,
        Situation::Combat
            | Situation::Boss
            | Situation::LowHealth
            | Situation::ObjectiveDefense
            | Situation::RacePressure
    )
}

fn respawn(scene: Situation) -> bool {
    matches!(
        scene,
        Situation::Downed | Situation::Death | Situation::Respawning | Situation::Spectating
    )
}

pub fn continues_phrase(previous: Situation, current: Situation) -> bool {
    previous == current
        || pressure(previous) && pressure(current)
        || respawn(previous) && respawn(current)
        || is_match_staging(previous) && is_match_staging(current)
}

/// Missing or contradictory readings reset quiet confirmation without changing audio.
#[derive(Default)]
pub struct Stability {
    pending: Option<(Detection, Instant, Instant)>,
}

impl Stability {
    pub fn observe(&mut self, now: Instant, reading: Option<Detection>) -> f32 {
        let Some(reading) = reading else {
            self.pending = None;
            return 0.0;
        };
        let since = self
            .pending
            .filter(|(previous, _, last)| {
                previous.evidence == reading.evidence
                    && continues_phrase(previous.situation, reading.situation)
                    && now.saturating_duration_since(*last) < Duration::from_secs(2)
            })
            .map_or(now, |(_, since, _)| since);
        self.pending = Some((reading, since, now));
        now.saturating_duration_since(since).as_secs_f32()
    }
}

/// Screen freshness and musical dwell are separate. Short cues do not renew themselves.
pub fn response(
    scene: Situation,
    evidence: Evidence,
    entering_match: bool,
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
    let (minimum_play, minimum_hold, maximum_fade) = if entering_match {
        (2.0, 0.0, 2.0)
    } else if matches!(evidence, Evidence::Motion | Evidence::GameBaseline) {
        // A running match without a new event is not proof that a fight has ended.
        (30.0, 20.0, 12.0)
    } else if is_match_staging(scene) {
        (2.0, 0.0, 2.0)
    } else if pressure(scene) {
        let hold = if evidence == Evidence::Hud { 0.5 } else { 0.0 };
        (8.0, hold, 3.0)
    } else if matches!(
        scene,
        Situation::Victory | Situation::Defeat | Situation::Results
    ) {
        (8.0, 0.0, 3.0)
    } else if respawn(scene) {
        (20.0, 6.0, 12.0)
    } else if scene == Situation::Recovery {
        (30.0, 6.0, 12.0)
    } else if scene == Situation::Menu || scene.is_preparation() {
        (20.0, 2.0, 12.0)
    } else {
        (30.0, 6.0, 12.0)
    };
    Some(Response {
        minimum_play,
        minimum_hold,
        fade: fade.min(maximum_fade),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn confirmed_events_change_mid_song_without_cutting_every_few_seconds() {
        for scene in [
            Situation::Combat,
            Situation::LowHealth,
            Situation::Results,
            Situation::Victory,
        ] {
            let timing = response(scene, Evidence::Text, false, 4.0).unwrap();
            assert_eq!(timing.minimum_play, 8.0, "{scene:?}");
            assert_eq!(timing.minimum_hold, 0.0, "{scene:?}");
            assert_eq!(timing.fade, 3.0, "{scene:?}");
        }
        let death = response(Situation::Death, Evidence::GameData, false, 4.0).unwrap();
        assert_eq!(death.minimum_play, 20.0);
        assert_eq!(death.minimum_hold, 6.0);
        assert_eq!(death.fade, 4.0);
    }

    #[test]
    fn leaving_match_staging_can_use_the_first_fresh_gameplay_baseline() {
        let timing = response(Situation::Traversal, Evidence::Motion, true, 6.0).unwrap();
        assert_eq!(timing.minimum_play, 2.0);
        assert_eq!(timing.minimum_hold, 0.0);
        assert_eq!(timing.fade, 2.0);
        assert!(is_match_staging(Situation::Loading));
        assert!(is_gameplay(Situation::Traversal));
        assert!(!is_gameplay(Situation::Results));
        assert!(!is_gameplay(Situation::Menu));
        assert!(is_in_match(Situation::Death));
        assert!(is_in_match(Situation::Respawning));
        assert!(is_in_match(Situation::Recovery));
    }

    #[test]
    fn sustained_activity_is_useful_but_a_capture_gap_cannot_trigger_a_fade() {
        let timing = response(Situation::Traversal, Evidence::Motion, false, 6.0).unwrap();
        assert_eq!(timing.minimum_play, 30.0);
        assert_eq!(timing.minimum_hold, 20.0);
        for evidence in [Evidence::Held, Evidence::Fixed] {
            assert!(response(Situation::Combat, evidence, false, 2.0).is_none());
        }
        for scene in [Situation::Dialogue, Situation::Cinematic] {
            assert!(response(scene, Evidence::Text, false, 2.0).is_none());
        }
    }

    #[test]
    fn repeated_short_quiet_gaps_do_not_complete_a_musical_release() {
        let now = Instant::now();
        let mut stability = Stability::default();
        for second in 0..180 {
            let combat = second % 12 < 2;
            let reading = Detection {
                situation: if combat {
                    Situation::Combat
                } else {
                    Situation::Traversal
                },
                evidence: if combat {
                    Evidence::GameData
                } else {
                    Evidence::GameBaseline
                },
            };
            let held = stability.observe(now + Duration::from_secs(second), Some(reading));
            if !combat {
                assert!(held < 20.0);
            }
        }
        let quiet = Detection {
            situation: Situation::Traversal,
            evidence: Evidence::GameBaseline,
        };
        stability.observe(now + Duration::from_secs(181), None);
        for second in 182..=202 {
            let held = stability.observe(now + Duration::from_secs(second), Some(quiet));
            assert_eq!(held, (second - 182) as f32);
        }
        assert_eq!(
            stability.observe(now + Duration::from_secs(205), Some(quiet)),
            0.0
        );
    }

    #[test]
    fn death_and_respawn_share_one_phrase_without_merging_revival_or_staging() {
        assert!(continues_phrase(Situation::Death, Situation::Respawning));
        assert!(continues_phrase(Situation::Combat, Situation::LowHealth));
        assert!(!continues_phrase(
            Situation::Respawning,
            Situation::Recovery
        ));
        assert!(!continues_phrase(Situation::Combat, Situation::Traversal));
        assert!(!continues_phrase(Situation::Waiting, Situation::Combat));
    }
}
