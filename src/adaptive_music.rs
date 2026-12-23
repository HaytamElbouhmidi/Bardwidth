//! Bardwidth v0.25.0 | When the music may change with a game, and how long every song stays.

use crate::{
    profile::{Situation, SituationRule},
    scenes::{Detection, Evidence},
};
use std::time::{Duration, Instant};

/// A song that ends within this time is not replaced. Its end is the better moment.
pub const ALMOST_OVER: f32 = 25.0;
const MAX_OBSERVATION_GAP: Duration = Duration::from_secs(3);
/// Fights often come back. The strong song is softer already, so it waits this long for the next
/// one, and longer in a game whose fights come back after a longer walk.
const QUIET_RELEASE: Duration = Duration::from_secs(45);
const LONGEST_QUIET_RELEASE: Duration = Duration::from_secs(120);
/// A shorter pause belongs to the same fight.
const SHORTEST_WALK: Duration = Duration::from_secs(8);
const ENTRY_WINDOW: Duration = Duration::from_secs(20);

/// How long every song plays before Bardwidth may change it by itself.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum PlayAtLeast {
    HalfMinute,
    #[default]
    Minute,
    TwoMinutes,
    WholeSong,
}

impl PlayAtLeast {
    pub const ALL: [Self; 4] = [
        Self::HalfMinute,
        Self::Minute,
        Self::TwoMinutes,
        Self::WholeSong,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Self::HalfMinute => "30 seconds",
            Self::Minute => "1 minute",
            Self::TwoMinutes => "2 minutes",
            Self::WholeSong => "The whole song",
        }
    }

    pub fn help(self) -> &'static str {
        match self {
            Self::HalfMinute => {
                "The music follows your game closely. Songs can change after 30 seconds."
            }
            Self::Minute => {
                "A balance between staying with a song and following your game. Songs can change after one minute."
            }
            Self::TwoMinutes => "Songs change less often. A short fight rarely changes the song.",
            Self::WholeSong => {
                "Every song plays to its end. Only the next song is chosen to fit your game."
            }
        }
    }

    pub fn seconds(self) -> f32 {
        match self {
            Self::HalfMinute => 30.0,
            Self::Minute => 60.0,
            Self::TwoMinutes => 120.0,
            Self::WholeSong => f32::INFINITY,
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Status {
    #[default]
    Idle,
    Disabled,
    Paused,
    ManualSong,
    ExplicitNext,
    RelatedMusic,
    OwnOrder,
    AwaitingCue,
    Confirming,
    HoldingPhrase,
    WholeSong,
    AlmostOver,
    Softer,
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
            Self::Disabled => "The music does not follow games",
            Self::Paused => "Music is paused",
            Self::ManualSong => "Playing your chosen song",
            Self::ExplicitNext => "Your next song comes first",
            Self::RelatedMusic => "Staying close to this song",
            Self::OwnOrder => "Playing your playlist in your order",
            Self::AwaitingCue => "Waiting to hear or see the game",
            Self::Confirming => "Checking that the change lasts",
            Self::HoldingPhrase => "This song plays a little longer first",
            Self::WholeSong => "This song plays to its end",
            Self::AlmostOver => "The next song fits this moment",
            Self::Softer => "Playing softer while it is quiet",
            Self::WaitingForQuiet => "Waiting to see if the fight is over",
            Self::CurrentFits => "This song fits",
            Self::FindingMatch => "Looking for a song that fits better",
            Self::Preparing => "Getting a fitting song ready",
            Self::Switching => "Changing to a fitting song",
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
    /// The last quiet times between two fights.
    walks: [Duration; 3],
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
        if !can_change_music(scene, evidence) {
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
        if is_pressure(scene) && (evidence.confirmed() || evidence == Evidence::Action) {
            let walk = self
                .last_pressure
                .map_or(Duration::ZERO, |last| now.saturating_duration_since(last));
            if walk > SHORTEST_WALK {
                self.walks.rotate_right(1);
                self.walks[0] = walk;
            }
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
        if response.minimum_play.is_infinite() {
            return Some(Status::WholeSong);
        }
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

    /// How long a strong song waits for the next fight. A walk of a minute between two fights is
    /// too short for a relaxed song of its own.
    fn quiet_release(&self) -> Duration {
        self.walks
            .into_iter()
            .filter(|walk| *walk < LONGEST_QUIET_RELEASE)
            .max()
            .map_or(QUIET_RELEASE, |walk| {
                walk.mul_f32(1.3)
                    .clamp(QUIET_RELEASE, LONGEST_QUIET_RELEASE)
            })
    }

    fn quiet_remaining(&self, reading: Detection, now: Instant) -> Duration {
        let scene = reading.situation;
        let baseline = matches!(reading.evidence, Evidence::Action | Evidence::GameBaseline)
            || !scene.is_lifecycle() && !scene.is_preparation();
        // A fight never waits for its own end.
        if self.starts_new_phase(scene) || is_pressure(scene) || !baseline {
            return Duration::ZERO;
        }
        self.last_pressure.map_or(Duration::ZERO, |last| {
            self.quiet_release()
                .saturating_sub(now.saturating_duration_since(last))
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
            // The whole song has no number of seconds. Zero stands for it in reports.
            minimum_listening_ms: if response.minimum_play.is_finite() {
                (response.minimum_play * 1000.0) as u64
            } else {
                0
            },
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

pub fn is_pressure(scene: Situation) -> bool {
    matches!(
        scene,
        Situation::Combat
            | Situation::Boss
            | Situation::LowHealth
            | Situation::ObjectiveDefense
            | Situation::RacePressure
    )
}

fn can_change_music(scene: Situation, evidence: Evidence) -> bool {
    !matches!(evidence, Evidence::Held | Evidence::Fixed) && !scene.is_narrative()
}

/// How far the energy of the playing song is from what the moment asks for. Its mood alone is no
/// reason to interrupt it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Misfit(pub u8);

/// The rules for one possible change. `at_least` is the time the listener chose for every song,
/// and nothing in here makes it shorter.
pub fn response(
    scene: Situation,
    evidence: Evidence,
    new_phase: bool,
    misfit: Misfit,
    at_least: PlayAtLeast,
    preferred_fade: f32,
) -> Option<Response> {
    if !can_change_music(scene, evidence) {
        return None;
    }
    let fade = if preferred_fade.is_finite() {
        preferred_fade.clamp(0.5, 12.0)
    } else {
        4.0
    };
    let at_least = at_least.seconds();
    // One step off is close. In a calmer moment such a song stays twice as long, but a fight
    // needs strong music as soon as the song had its time.
    let close = misfit.0 < 2;
    let minimum_play = if close && !new_phase && !is_pressure(scene) {
        at_least * 2.0
    } else {
        at_least
    };
    let (minimum_play, minimum_hold) = if new_phase {
        (minimum_play, 0.5)
    } else if evidence == Evidence::GameBaseline {
        (minimum_play.max(60.0), 20.0)
    } else if is_pressure(scene) || scene.is_outcome() {
        // A change has to be worth it, so the fight has to last a moment.
        let hold = match evidence {
            Evidence::Hud | Evidence::Action => 3.0,
            _ => 1.0,
        };
        (minimum_play, if close { 5.0 } else { hold })
    } else if evidence == Evidence::Action {
        (minimum_play, if close { 20.0 } else { 6.0 })
    } else if scene.is_preparation() {
        (minimum_play, 8.0)
    } else {
        (minimum_play, 10.0)
    };
    Some(Response {
        minimum_play,
        minimum_hold,
        fade,
    })
}

/// A song that was almost over starts again after a break, so it never plays for just a few
/// seconds. A length of zero is unknown.
pub fn worth_resuming(position: f32, length: f32) -> bool {
    position.is_finite() && position > 0.0 && (length <= 0.0 || position < length - ALMOST_OVER)
}

/// How much a strong song steps back while the moment asks for less. The song itself goes on.
pub fn softness(song_energy: u8, wanted_energy: u8) -> f32 {
    match song_energy.saturating_sub(wanted_energy) {
        0 => 0.0,
        1 => 0.5,
        _ => 1.0,
    }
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
    fn a_saved_song_goes_on_unless_only_its_last_seconds_are_left() {
        assert!(worth_resuming(90.0, 200.0));
        assert!(worth_resuming(174.0, 200.0));
        assert!(worth_resuming(4_000.0, 0.0));
        for (position, length) in [(176.0, 200.0), (200.0, 200.0), (20.0, 40.0), (0.0, 200.0)] {
            assert!(!worth_resuming(position, length), "{position} of {length}");
        }
        assert!(!worth_resuming(f32::NAN, 200.0));
    }

    const WRONG: Misfit = Misfit(2);
    const CLOSE: Misfit = Misfit(1);

    fn timing(scene: Situation, evidence: Evidence, misfit: Misfit) -> Response {
        response(scene, evidence, false, misfit, PlayAtLeast::Minute, 4.0).unwrap()
    }

    #[test]
    fn nothing_makes_a_song_play_shorter_than_the_listener_chose() {
        let scenes = [
            Situation::Combat,
            Situation::Boss,
            Situation::LowHealth,
            Situation::Death,
            Situation::Respawning,
            Situation::Recovery,
            Situation::Planning,
            Situation::Victory,
            Situation::Waiting,
            Situation::Loading,
            Situation::Menu,
            Situation::Exploration,
            Situation::Traversal,
        ];
        let evidence = [
            Evidence::Action,
            Evidence::Hud,
            Evidence::Text,
            Evidence::GameData,
            Evidence::GameBaseline,
        ];
        for at_least in PlayAtLeast::ALL {
            for scene in scenes {
                for evidence in evidence {
                    for new_phase in [false, true] {
                        for misfit in [CLOSE, WRONG] {
                            let timing =
                                response(scene, evidence, new_phase, misfit, at_least, 0.5)
                                    .unwrap();
                            assert!(
                                timing.minimum_play >= at_least.seconds(),
                                "{scene:?} {evidence:?} {new_phase} {misfit:?} {at_least:?}"
                            );
                            assert!(timing.minimum_play >= 30.0);
                        }
                    }
                }
            }
        }
    }

    #[test]
    fn a_close_song_stays_longer_except_in_a_fight_and_the_fade_is_the_listeners() {
        for fade in [0.5, 4.0, 8.0, 12.0] {
            for (scene, close) in [(Situation::Combat, 60.0), (Situation::Exploration, 120.0)] {
                let evidence = Evidence::Action;
                let of = |misfit| {
                    response(scene, evidence, false, misfit, PlayAtLeast::Minute, fade).unwrap()
                };
                assert_eq!(of(WRONG).minimum_play, 60.0);
                assert_eq!(of(CLOSE).minimum_play, close);
                assert!(of(CLOSE).minimum_hold > of(WRONG).minimum_hold);
                assert_eq!(of(WRONG).fade, fade);
            }
        }
        assert!(PlayAtLeast::WholeSong.seconds().is_infinite());
    }

    #[test]
    fn a_strong_song_waits_longer_where_fights_come_back() {
        let start = Instant::now();
        let mut continuity = Continuity::default();
        let mut fight = |second| {
            continuity.observe(
                Situation::Combat,
                rule(Situation::Combat),
                Evidence::Action,
                false,
                start + Duration::from_secs(second),
            );
            continuity.quiet_release().as_secs()
        };
        assert_eq!(fight(0), 45);
        // Breath between two blows, then a short walk.
        assert_eq!(fight(6), 45);
        assert_eq!(fight(36), 45);
        // Fights that come back after a minute.
        assert!((77..=78).contains(&fight(96)));
        assert!((77..=78).contains(&fight(106)));
        assert_eq!(fight(206), 120);
        // A long journey says nothing about the next short walk.
        assert_eq!(fight(1_206), 120);
        assert_eq!(fight(1_236), 120);
        assert_eq!(fight(1_266), 45);
    }

    #[test]
    fn a_strong_song_steps_back_in_a_quiet_moment_and_a_fitting_one_never_does() {
        assert_eq!(softness(2, 0), 1.0);
        assert_eq!(softness(2, 1), 0.5);
        assert_eq!(softness(1, 0), 0.5);
        for (song, wanted) in [(0, 0), (0, 2), (1, 2), (2, 2), (1, 1)] {
            assert_eq!(softness(song, wanted), 0.0);
        }
    }

    #[test]
    fn a_whole_song_never_changes_with_the_game() {
        let start = Instant::now();
        let mut continuity = Continuity::default();
        let scene = Situation::Combat;
        for second in 0..30 {
            let now = start + Duration::from_secs(second);
            continuity.observe(scene, rule(scene), Evidence::Action, false, now);
        }
        let timing = response(
            scene,
            Evidence::Action,
            false,
            WRONG,
            PlayAtLeast::WholeSong,
            4.0,
        )
        .unwrap();
        let now = start + Duration::from_secs(30);
        let reading = reading(scene, Evidence::Action);
        assert_eq!(
            continuity.waiting(reading, rule(scene), timing, 3_000.0, now),
            Some(Status::WholeSong)
        );
        assert_eq!(
            continuity
                .diagnostic_timing(reading, rule(scene), timing, now)
                .minimum_listening_ms,
            0
        );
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
        let timing = timing(scene, Evidence::GameBaseline, WRONG);
        for second in 1..45 {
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
        let now = start + Duration::from_secs(45);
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
                let timing = timing(scene, evidence, WRONG);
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
        let timing = response(
            Situation::Traversal,
            Evidence::Action,
            true,
            CLOSE,
            PlayAtLeast::Minute,
            4.0,
        )
        .unwrap();
        // A new match is noticed at once, but the song of the loading screen still gets its time.
        assert_eq!((timing.minimum_play, timing.minimum_hold), (60.0, 0.5));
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
        let timing = timing(Situation::LowHealth, Evidence::GameData, WRONG);
        assert!(
            continuity
                .waiting(
                    reading(Situation::LowHealth, Evidence::GameData),
                    rule(Situation::LowHealth),
                    timing,
                    61.0,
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
                61.0,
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
            assert!(!can_change_music(Situation::Combat, evidence));
        }
        for scene in [Situation::Dialogue, Situation::Cinematic] {
            assert!(!can_change_music(scene, Evidence::Text));
            let none = response(
                scene,
                Evidence::Text,
                false,
                WRONG,
                PlayAtLeast::Minute,
                4.0,
            );
            assert_eq!(none, None);
        }
    }
}
