//! Bardwidth v0.20.0 | Timely music transitions from fresh, corroborated game context.

use crate::{profile::Situation, scenes::Evidence};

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

/// Confirmation belongs to the scene tracker. These short holds prevent audio churn.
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
        2.0
    };
    let (minimum_play, minimum_hold, maximum_fade) = if entering_match {
        (1.5, 0.25, 0.75)
    } else if matches!(evidence, Evidence::Motion | Evidence::GameBaseline) {
        // Sustained activity can change the soundtrack without claiming a named event.
        (12.0, 3.0, 2.0)
    } else if is_match_staging(scene) || scene == Situation::Menu {
        (1.5, 0.0, 0.75)
    } else if matches!(
        scene,
        Situation::Combat
            | Situation::Boss
            | Situation::LowHealth
            | Situation::ObjectiveDefense
            | Situation::RacePressure
            | Situation::Downed
            | Situation::Death
            | Situation::Respawning
            | Situation::Recovery
            | Situation::Results
            | Situation::Victory
            | Situation::Defeat
    ) {
        let hold = if evidence == Evidence::Hud { 0.5 } else { 0.0 };
        (1.5, hold, 0.75)
    } else if scene.is_preparation() {
        (4.0, 0.5, 1.5)
    } else {
        (6.0, 1.0, 2.0)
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
    fn short_confirmed_events_do_not_wait_for_the_song_to_end() {
        for scene in [
            Situation::ReadyCheck,
            Situation::Combat,
            Situation::LowHealth,
            Situation::Death,
            Situation::Recovery,
            Situation::Respawning,
            Situation::Results,
            Situation::Victory,
        ] {
            let timing = response(scene, Evidence::Text, false, 8.0).unwrap();
            assert_eq!(timing.minimum_play, 1.5, "{scene:?}");
            assert_eq!(timing.minimum_hold, 0.0, "{scene:?}");
            assert_eq!(timing.fade, 0.75, "{scene:?}");
        }
    }

    #[test]
    fn leaving_match_staging_can_use_the_first_fresh_gameplay_baseline() {
        let timing = response(Situation::Traversal, Evidence::Motion, true, 6.0).unwrap();
        assert_eq!(timing.minimum_play, 1.5);
        assert_eq!(timing.minimum_hold, 0.25);
        assert_eq!(timing.fade, 0.75);
        assert!(is_match_staging(Situation::Loading));
        assert!(is_gameplay(Situation::Traversal));
        assert!(!is_gameplay(Situation::Results));
        assert!(!is_gameplay(Situation::Menu));
    }

    #[test]
    fn sustained_activity_is_useful_but_a_capture_gap_cannot_trigger_a_fade() {
        let timing = response(Situation::Traversal, Evidence::Motion, false, 6.0).unwrap();
        assert_eq!(timing.minimum_play, 12.0);
        assert_eq!(timing.minimum_hold, 3.0);
        for evidence in [Evidence::Held, Evidence::Fixed] {
            assert!(response(Situation::Combat, evidence, false, 2.0).is_none());
        }
        for scene in [Situation::Dialogue, Situation::Cinematic] {
            assert!(response(scene, Evidence::Text, false, 2.0).is_none());
        }
    }
}
