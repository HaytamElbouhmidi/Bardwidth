//! Bardwidth v0.20.0 | Fresh game data and screen evidence with lifecycle precedence.

use crate::{game_text::HudText, profile::Situation};
use std::time::{Duration, Instant};

const HOLD_CUE: Duration = Duration::from_millis(2_500);
const MAX_CAPTURE_GAP: Duration = Duration::from_millis(1_250);
const VISUAL_CONFIRMATION: Duration = Duration::from_millis(150);
const LOW_HEALTH_CONFIRMATION: Duration = Duration::from_millis(750);
const LOW_HEALTH_MAX_SAMPLE_GAP: Duration = Duration::from_millis(650);
const TEXT_CONFIRMATION: Duration = Duration::from_millis(500);
const TEXT_HOLD: Duration = Duration::from_secs(10);
const LIVE_TEXT_MAX_AGE: Duration = Duration::from_secs(3);
const PHASE_HOLD: Duration = Duration::from_secs(4);
const MAX_TEXT_RESULT_AGE: Duration = Duration::from_secs(4);
const MAX_INACTIVE_RESULT_AGE: Duration = Duration::from_millis(2_500);
const TEXT_CONFIRMATION_WINDOW: Duration = Duration::from_secs(12);
const TEXT_CONTRADICTION_HOLD: Duration = Duration::from_millis(1_250);
const CROSS_CHECK_WINDOW: Duration = Duration::from_millis(1_500);
const MOTION_RISE: Duration = Duration::from_secs(3);
const MOTION_FALL: Duration = Duration::from_secs(5);
const LOW_HEALTH: f32 = 0.30;
const RECOVERED_HEALTH: f32 = 0.42;

/// Keep an optional window-title cue for games that share an executable.
pub fn profile_key(input: &str) -> Option<String> {
    let mut exes = crate::game::normalize_targets(profile_exe(input));
    if exes.len() != 1 {
        return None;
    }
    let exe = exes.pop()?;
    match profile_title(input) {
        None => Some(exe),
        Some(phrase) if phrase.len() <= 120 && !phrase.chars().any(char::is_control) => {
            Some(format!("{exe}|{}", phrase.to_lowercase()))
        }
        Some(_) => None,
    }
}

pub fn profile_exe(key: &str) -> &str {
    key.split_once('|').map_or(key, |(exe, _)| exe).trim()
}

pub fn profile_title(key: &str) -> Option<&str> {
    key.split_once('|')
        .map(|(_, title)| title.trim())
        .filter(|title| !title.is_empty())
}

pub fn matching_profile<'a>(
    keys: impl Iterator<Item = &'a String>,
    exe: &str,
    title: &str,
) -> Option<&'a str> {
    let title = title.to_lowercase();
    keys.filter(|key| profile_exe(key) == exe)
        .filter_map(|key| {
            let phrase = profile_title(key)?;
            title
                .contains(phrase)
                .then_some((key.as_str(), phrase.len()))
        })
        .max_by_key(|(_, specificity)| *specificity)
        .map(|(key, _)| key)
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Evidence {
    Health,
    GameData,
    GameBaseline,
    Visual,
    Hud,
    Text,
    Fixed,
    Held,
    Motion,
}

impl Evidence {
    pub fn label(self) -> &'static str {
        match self {
            Self::Health => "Player health",
            Self::GameData => "Local game data",
            Self::GameBaseline => "Local match baseline",
            Self::Visual => "Custom visual cue",
            Self::Hud => "On-screen HUD cue",
            Self::Text => "On-screen text",
            Self::Fixed => "Fixed intensity for this game",
            Self::Held => "Holding the last confirmed cue",
            Self::Motion => "Motion estimate",
        }
    }

    pub fn confirmed(self) -> bool {
        !matches!(
            self,
            Self::Motion | Self::GameBaseline | Self::Fixed | Self::Held
        )
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Detection {
    pub situation: Situation,
    pub evidence: Evidence,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct LiveObservation {
    pub detection: Detection,
    pub provisional: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct GameSignal {
    pub situation: Situation,
    pub observed_at: Instant,
    pub expires_at: Instant,
}

impl GameSignal {
    fn fresh(self, now: Instant) -> bool {
        self.observed_at <= now
            && now < self.expires_at
            && self.expires_at.saturating_duration_since(self.observed_at) <= Duration::from_secs(8)
    }

    fn detection(self) -> Detection {
        Detection {
            situation: self.situation,
            evidence: Evidence::GameData,
        }
    }
}

/// Distinguish a scheduled capture interval from an unavailable source.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum CaptureState {
    Fresh,
    Throttled,
    #[default]
    Missing,
}

struct VisualCandidate {
    detection: Detection,
    since: Instant,
    last_sample: Instant,
}

fn begins_new_match(situation: Situation) -> bool {
    situation.is_queue_phase() || matches!(situation, Situation::Preparation | Situation::Loading)
}

#[derive(Default)]
pub struct Tracker {
    low_health: bool,
    phase_zero_health: bool,
    post_outcome: bool,
    post_outcome_zero_health: bool,
    last_capture: Option<Instant>,
    capture_available: bool,
    last_capture_failure: Option<Instant>,
    last_visual_decision: Option<Detection>,
    visual: Option<(Detection, Instant)>,
    visual_candidate: Option<VisualCandidate>,
    text: Option<(Situation, Instant)>,
    text_origin: Option<Instant>,
    text_observation: Option<(Situation, Instant)>,
    text_candidate: Option<(Situation, Instant)>,
    last_text_capture: Option<Instant>,
    missed_text: bool,
    inactive_until: Option<Instant>,
    motion: Option<Situation>,
    motion_candidate: Option<(Situation, Instant)>,
    motion_observation: Option<(Situation, Instant)>,
    last_decision: Option<Detection>,
    direct_observation: Option<Instant>,
    game_signal: Option<GameSignal>,
    last_game_signal: Option<Instant>,
    game_baseline: Option<GameSignal>,
}

impl Tracker {
    /// A running local match supplies an estimate when stronger scene evidence is absent.
    pub fn observe_game_baseline(&mut self, now: Instant, baseline: Option<GameSignal>) {
        let Some(baseline) = baseline.filter(|baseline| baseline.fresh(now)) else {
            self.game_baseline = None;
            return;
        };
        if self
            .game_baseline
            .is_none_or(|previous| baseline.observed_at >= previous.observed_at)
        {
            self.game_baseline = Some(baseline);
        }
    }

    fn game_baseline(&self, now: Instant) -> Option<Detection> {
        self.game_baseline
            .filter(|baseline| !self.post_outcome && baseline.fresh(now))
            .map(|baseline| Detection {
                situation: baseline.situation,
                evidence: Evidence::GameBaseline,
            })
    }

    pub fn observe_game_signal(&mut self, now: Instant, signal: Option<GameSignal>) {
        let Some(signal) = signal.filter(|signal| signal.fresh(now)) else {
            self.game_signal = None;
            return;
        };
        if self
            .last_game_signal
            .is_some_and(|last| signal.observed_at <= last)
            && self.game_signal != Some(signal)
        {
            return;
        }
        self.last_game_signal = Some(signal.observed_at);
        self.game_signal = Some(signal);
    }

    #[cfg(test)]
    pub fn observe_text(&mut self, now: Instant, reading: HudText) {
        self.observe_text_at(now, now, reading);
    }

    /// Keep the capture time so a slow read cannot renew an old scene.
    pub fn observe_text_at(&mut self, now: Instant, captured: Instant, reading: HudText) {
        let max_age = match reading {
            HudText::Scene(scene) if scene.is_lifecycle() => MAX_INACTIVE_RESULT_AGE,
            HudText::Inactive => MAX_INACTIVE_RESULT_AGE,
            _ => MAX_TEXT_RESULT_AGE,
        };
        if captured > now
            || now.saturating_duration_since(captured) >= max_age
            || self.last_text_capture.is_some_and(|last| captured <= last)
            || self
                .last_capture_failure
                .is_some_and(|failed| captured <= failed)
        {
            return;
        }
        self.last_text_capture = Some(captured);
        self.text_observation = match reading {
            HudText::Scene(situation) => Some((situation, captured)),
            HudText::Inactive | HudText::Unknown => None,
        };
        let situation = match reading {
            HudText::Inactive => {
                self.inactive_until = Some(captured + TEXT_HOLD);
                self.low_health = false;
                self.clear_observations();
                return;
            }
            HudText::Unknown => {
                if let Some(until) = &mut self.inactive_until {
                    *until = (*until).min(now + TEXT_CONTRADICTION_HOLD);
                }
                // One missed OCR reading is common when the HUD animates. Let the
                // existing deadline stand until the next reading.
                if self.missed_text || self.text.is_some_and(|(scene, _)| scene.is_lifecycle()) {
                    self.text_candidate = None;
                    self.shorten_text_hold(now);
                }
                self.missed_text = true;
                return;
            }
            HudText::Scene(situation) => situation,
        };
        self.inactive_until = None;
        self.missed_text = false;
        if situation.is_outcome() {
            if !self.post_outcome {
                self.post_outcome_zero_health = false;
            }
            self.post_outcome = true;
        } else if !situation.is_interruption() || begins_new_match(situation) {
            self.post_outcome = false;
            self.post_outcome_zero_health = false;
        }

        if situation.is_lifecycle() {
            // A corroborated phase replaces the old match's bars, health and motion.
            let zero_seen = self.phase_zero_health
                && self.text.is_some_and(|(previous, _)| previous == situation);
            self.clear_observations();
            self.low_health = false;
            self.phase_zero_health = zero_seen;
            self.text_observation = Some((situation, captured));
            self.text = Some((situation, captured + PHASE_HOLD));
            self.text_origin = Some(captured);
            return;
        }
        if self.text.is_some_and(|(scene, _)| scene.is_lifecycle()) {
            self.text = None;
            self.text_origin = None;
            self.last_visual_decision = None;
            self.low_health = false;
        }

        if let Some(candidate) = &self.visual_candidate
            && candidate.detection.situation == situation
            && now.saturating_duration_since(candidate.last_sample) <= CROSS_CHECK_WINDOW
        {
            self.visual = Some((candidate.detection, candidate.last_sample + HOLD_CUE));
        }
        if self
            .text
            .is_some_and(|(previous, until)| previous == situation && now < until)
        {
            self.text = Some((situation, captured + TEXT_HOLD));
            self.text_origin = Some(captured);
            self.text_candidate = None;
            return;
        }
        self.shorten_text_hold(now);
        let previous = self
            .text_candidate
            .filter(|(previous, _)| *previous == situation)
            .map(|(_, observed)| captured.saturating_duration_since(observed));
        match previous {
            Some(age) if (TEXT_CONFIRMATION..=TEXT_CONFIRMATION_WINDOW).contains(&age) => {
                self.text = Some((situation, captured + TEXT_HOLD));
                self.text_origin = Some(captured);
                self.text_candidate = None;
            }
            Some(age) if age < TEXT_CONFIRMATION => {}
            _ => self.text_candidate = Some((situation, captured)),
        }
    }

    pub fn inactive(&self, now: Instant) -> bool {
        self.capture_fresh(now) && self.inactive_until.is_some_and(|until| now < until)
    }

    /// Return the music decision only while its latest matching evidence is current.
    /// Missing or contradictory samples can clear this without changing the music hold.
    pub fn current_observation(&self, now: Instant) -> Option<Detection> {
        let decision = self.last_decision?;
        let fresh = |observed, limit| now.saturating_duration_since(observed) < limit;
        let supported = match decision.evidence {
            Evidence::Visual | Evidence::Hud => {
                self.capture_fresh(now)
                    && self.visual_candidate.as_ref().is_some_and(|candidate| {
                        candidate.detection == decision
                            && fresh(candidate.last_sample, MAX_CAPTURE_GAP)
                    })
            }
            Evidence::Text => {
                self.capture_fresh(now)
                    && self.text_observation.is_some_and(|(situation, observed)| {
                        let limit = if situation.is_lifecycle() {
                            PHASE_HOLD
                        } else {
                            LIVE_TEXT_MAX_AGE
                        };
                        situation == decision.situation && fresh(observed, limit)
                    })
            }
            Evidence::Health | Evidence::Motion => self
                .direct_observation
                .is_some_and(|observed| fresh(observed, MAX_CAPTURE_GAP)),
            Evidence::GameData => self
                .game_signal
                .is_some_and(|signal| signal.fresh(now) && signal.detection() == decision),
            Evidence::GameBaseline => self.game_baseline(now) == Some(decision),
            Evidence::Fixed | Evidence::Held => false,
        };
        supported.then_some(decision)
    }

    /// Expose a current estimate before the separate music confirmation finishes.
    pub fn live_observation(&self, now: Instant) -> Option<LiveObservation> {
        if self.inactive(now) && self.game_signal.is_none_or(|signal| !signal.fresh(now))
            || self
                .last_decision
                .is_some_and(|decision| decision.evidence == Evidence::Held)
        {
            return None;
        }
        let current = self.current_observation(now);
        if !self.capture_fresh(now) {
            return current
                .filter(|detection| {
                    matches!(
                        detection.evidence,
                        Evidence::Health | Evidence::GameData | Evidence::GameBaseline
                    )
                })
                .map(|detection| LiveObservation {
                    detection,
                    provisional: detection.evidence == Evidence::GameBaseline,
                });
        }
        let fresh = |observed, limit| now.saturating_duration_since(observed) < limit;
        let text = self
            .text_observation
            .filter(|(situation, observed)| {
                let limit = if situation.is_lifecycle() {
                    PHASE_HOLD
                } else {
                    LIVE_TEXT_MAX_AGE
                };
                fresh(*observed, limit)
            })
            .map(|(situation, _)| Detection {
                situation,
                evidence: Evidence::Text,
            });
        let visual = self
            .visual_candidate
            .as_ref()
            .filter(|candidate| fresh(candidate.last_sample, MAX_CAPTURE_GAP))
            .map(|candidate| candidate.detection);
        let motion = self
            .motion_observation
            .filter(|(_, observed)| fresh(*observed, MAX_CAPTURE_GAP))
            .map(|(situation, _)| Detection {
                situation,
                evidence: Evidence::Motion,
            });
        let phase = visual
            .filter(|detection| {
                detection.evidence == Evidence::Visual && detection.situation.is_lifecycle()
            })
            .or(text.filter(|detection| detection.situation.is_lifecycle()));
        if let Some(detection) = phase {
            return Some(LiveObservation {
                detection,
                provisional: current != Some(detection),
            });
        }
        if let Some(detection) = current
            .filter(|detection| matches!(detection.evidence, Evidence::Health | Evidence::GameData))
        {
            return Some(LiveObservation {
                detection,
                provisional: false,
            });
        }
        let detection = text
            .filter(|detection| detection.situation.is_outcome())
            .or(visual.filter(|detection| detection.evidence == Evidence::Visual))
            .or(text.filter(|detection| {
                matches!(
                    detection.situation,
                    Situation::Victory | Situation::Recovery
                )
            }))
            .or(visual)
            .or(text)
            .or(motion)
            .or(self.game_baseline(now))?;
        Some(LiveObservation {
            detection,
            provisional: matches!(
                detection.evidence,
                Evidence::Motion | Evidence::GameBaseline
            ) || current != Some(detection),
        })
    }

    fn capture_fresh(&self, now: Instant) -> bool {
        self.capture_available && self.capture_recent(now)
    }

    fn capture_recent(&self, now: Instant) -> bool {
        self.last_capture
            .is_some_and(|last| now.saturating_duration_since(last) < MAX_CAPTURE_GAP)
    }

    fn shorten_text_hold(&mut self, now: Instant) {
        if let Some((_, until)) = &mut self.text {
            *until = (*until).min(now + TEXT_CONTRADICTION_HOLD);
        }
    }

    fn clear_observations(&mut self) {
        self.phase_zero_health = false;
        self.last_visual_decision = None;
        self.visual = None;
        self.visual_candidate = None;
        self.text = None;
        self.text_origin = None;
        self.text_observation = None;
        self.text_candidate = None;
        self.missed_text = false;
        self.motion = None;
        self.motion_candidate = None;
        self.motion_observation = None;
        self.last_decision = None;
        self.direct_observation = None;
    }

    fn observe_visual(&mut self, now: Instant, sample: Option<Detection>) {
        let Some(detection) = sample else {
            self.visual_candidate = None;
            return;
        };
        let unchanged = self
            .visual
            .is_some_and(|(current, until)| current == detection && now < until);
        let agrees_with_text = !self.missed_text
            && self.text_candidate.is_some_and(|(situation, observed)| {
                situation == detection.situation
                    && now.saturating_duration_since(observed) <= CROSS_CHECK_WINDOW
            });
        // A brief damage flash can look like the persistent low-health vignette.
        let (confirmation, max_gap) =
            if detection.evidence == Evidence::Hud && detection.situation == Situation::LowHealth {
                (LOW_HEALTH_CONFIRMATION, LOW_HEALTH_MAX_SAMPLE_GAP)
            } else {
                (VISUAL_CONFIRMATION, MAX_CAPTURE_GAP)
            };
        let candidate = self.visual_candidate.take().filter(|pending| {
            pending.detection == detection
                && now.saturating_duration_since(pending.last_sample) < max_gap
        });
        let since = candidate.map_or(now, |pending| pending.since);
        if unchanged || agrees_with_text || now.saturating_duration_since(since) >= confirmation {
            self.visual = Some((detection, now + HOLD_CUE));
        }
        self.visual_candidate = Some(VisualCandidate {
            detection,
            since,
            last_sample: now,
        });
    }

    fn observe_motion(&mut self, now: Instant, sample: Option<Situation>) {
        let Some(situation) = sample else {
            self.motion_candidate = None;
            return;
        };
        let initial = if situation == Situation::Combat {
            Situation::Traversal
        } else {
            situation
        };
        let current = *self.motion.get_or_insert(initial);
        if current == situation {
            self.motion_candidate = None;
        } else if let Some((candidate, since)) = self
            .motion_candidate
            .filter(|(candidate, _)| *candidate == situation)
        {
            let hold = if situation == Situation::Combat || current == Situation::Exploration {
                MOTION_RISE
            } else {
                MOTION_FALL
            };
            if now.saturating_duration_since(since) >= hold {
                self.motion = Some(candidate);
                self.motion_candidate = None;
            }
        } else {
            self.motion_candidate = Some((situation, now));
        }
    }

    #[cfg(test)]
    pub fn update(
        &mut self,
        now: Instant,
        health: Option<f32>,
        visual_sample: Option<Option<Detection>>,
        fallback: Option<Situation>,
    ) -> Option<Detection> {
        let capture = if visual_sample.is_some() || fallback.is_some() {
            CaptureState::Fresh
        } else {
            CaptureState::Missing
        };
        self.update_after_capture(now, health, visual_sample, fallback, capture)
    }

    /// Skipped polling ticks retain timestamps. Failed captures stop live labels.
    pub fn update_after_capture(
        &mut self,
        now: Instant,
        health: Option<f32>,
        visual_sample: Option<Option<Detection>>,
        fallback: Option<Situation>,
        capture: CaptureState,
    ) -> Option<Detection> {
        let previous = self.last_decision;
        let decision = self.update_music(now, health, visual_sample, fallback, capture);
        self.last_decision = decision;
        self.direct_observation = match decision {
            Some(Detection {
                evidence: Evidence::Health,
                ..
            }) if health.is_some_and(|value| (0.0..=1.0).contains(&value)) => Some(now),
            Some(Detection {
                situation,
                evidence: Evidence::Motion,
            }) if capture == CaptureState::Fresh && fallback == Some(situation) => Some(now),
            Some(Detection {
                evidence: Evidence::Motion,
                ..
            }) if capture == CaptureState::Throttled && decision == previous => {
                self.direct_observation
            }
            _ => None,
        };
        decision
    }

    fn update_music(
        &mut self,
        now: Instant,
        health: Option<f32>,
        visual_sample: Option<Option<Detection>>,
        fallback: Option<Situation>,
        capture: CaptureState,
    ) -> Option<Detection> {
        if self.last_capture.is_some() && !self.capture_recent(now) {
            self.inactive_until = None;
            self.last_capture = None;
            self.capture_available = false;
            self.clear_observations();
        }
        match capture {
            CaptureState::Fresh => {
                self.last_capture = Some(now);
                self.capture_available = true;
            }
            CaptureState::Throttled => {}
            CaptureState::Missing => {
                self.capture_available = false;
                self.last_capture_failure = Some(now);
                self.text_observation = None;
                self.text_candidate = None;
                self.visual_candidate = None;
                self.motion_observation = None;
                self.motion_candidate = None;
                self.direct_observation = None;
            }
        }
        let captured = self.capture_fresh(now);
        if self.inactive(now) && self.game_signal.is_none_or(|signal| !signal.fresh(now)) {
            return None;
        }
        if capture == CaptureState::Fresh
            && let Some(sample) = visual_sample
        {
            let phase = self
                .text
                .is_some_and(|(scene, until)| scene.is_lifecycle() && now < until);
            // Background HUD artwork cannot interrupt a specific lifecycle panel.
            self.observe_visual(
                now,
                sample.filter(|sample| {
                    let custom = sample.evidence == Evidence::Visual;
                    let outcome_compatible = !self.post_outcome
                        || custom
                            && !matches!(
                                sample.situation,
                                Situation::Downed
                                    | Situation::Death
                                    | Situation::Respawning
                                    | Situation::Spectating
                            );
                    outcome_compatible && (!phase || custom && sample.situation.is_lifecycle())
                }),
            );
        }
        let mut vision = self
            .visual
            .filter(|(_, until)| now < *until)
            .map(|(detection, _)| detection);
        let mut text = self
            .text
            .filter(|(_, until)| now < *until)
            .map(|(situation, _)| Detection {
                situation,
                evidence: Evidence::Text,
            });

        let superseded_phase = self
            .game_signal
            .filter(|signal| signal.fresh(now))
            .is_some_and(|signal| {
                self.text
                    .zip(self.text_origin)
                    .is_some_and(|((phase, _), observed)| {
                        signal.observed_at > observed
                            && matches!(
                                phase,
                                Situation::Menu
                                    | Situation::Loading
                                    | Situation::Reconnecting
                                    | Situation::Downed
                                    | Situation::Death
                                    | Situation::Respawning
                                    | Situation::Spectating
                            )
                    })
            });
        if superseded_phase {
            // A new local action or recovery must not wait out an older OCR phase.
            self.text = None;
            self.text_origin = None;
            self.text_observation = None;
            self.text_candidate = None;
            self.phase_zero_health = false;
            text = None;
        }

        let health = health.filter(|value| (0.0..=1.0).contains(value));
        if vision
            .is_some_and(|cue| cue.evidence == Evidence::Visual && !cue.situation.is_lifecycle())
        {
            self.post_outcome = false;
            self.post_outcome_zero_health = false;
        }
        if self.post_outcome {
            if health == Some(0.0) {
                self.post_outcome_zero_health = true;
            } else if self.post_outcome_zero_health && health.is_some_and(|value| value > 0.0) {
                self.post_outcome = false;
                self.post_outcome_zero_health = false;
            }
        }
        let phase = vision
            .filter(|detection| {
                detection.evidence == Evidence::Visual && detection.situation.is_lifecycle()
            })
            .or(text.filter(|detection| detection.situation.is_lifecycle()));
        if let Some(phase) = phase.filter(|_| captured) {
            if matches!(phase.situation, Situation::Death | Situation::Respawning)
                && health == Some(0.0)
            {
                self.phase_zero_health = true;
            }
            let alive_again = matches!(phase.situation, Situation::Death | Situation::Respawning)
                && self.phase_zero_health
                && health.is_some_and(|value| value > 0.0);
            if !alive_again {
                if phase.situation.is_outcome() {
                    self.post_outcome = true;
                    self.post_outcome_zero_health |= health == Some(0.0);
                } else if begins_new_match(phase.situation) {
                    self.post_outcome = false;
                    self.post_outcome_zero_health = false;
                }
                self.low_health = false;
                self.motion = None;
                self.motion_candidate = None;
                self.motion_observation = None;
                if phase.evidence == Evidence::Visual {
                    self.text = None;
                    self.text_origin = None;
                    self.text_observation = None;
                    self.text_candidate = None;
                }
                self.last_visual_decision = Some(phase);
                return Some(phase);
            }
            self.text = None;
            self.text_origin = None;
            self.text_observation = None;
            self.text_candidate = None;
            self.visual = None;
            self.visual_candidate = None;
            self.last_visual_decision = None;
            self.phase_zero_health = false;
            vision = None;
            text = None;
        }
        if capture == CaptureState::Fresh {
            self.motion_observation = fallback.map(|situation| (situation, now));
            self.observe_motion(now, fallback);
        }
        if !self.post_outcome
            && let Some(signal) = self.game_signal.filter(|signal| signal.fresh(now))
        {
            return Some(signal.detection());
        }
        // A finished match's health response cannot turn results back into death or danger.
        let health = health.filter(|_| !self.post_outcome);
        self.low_health = health.is_some_and(|value| {
            value > 0.
                && value
                    <= if self.low_health {
                        RECOVERED_HEALTH
                    } else {
                        LOW_HEALTH
                    }
        });
        if self.low_health || health == Some(0.0) {
            return Some(Detection {
                situation: if self.low_health {
                    Situation::LowHealth
                } else {
                    Situation::Death
                },
                evidence: Evidence::Health,
            });
        }

        if !captured {
            let held_phase = vision
                .filter(|detection| detection.situation.is_lifecycle())
                .or(text.filter(|detection| detection.situation.is_lifecycle()));
            if held_phase.is_none()
                && let Some(baseline) = self.game_baseline(now)
            {
                return Some(baseline);
            }
            // A failed capture must not replace the previous cue with a motion guess.
            return self.last_visual_decision.map(|previous| Detection {
                evidence: Evidence::Held,
                ..previous
            });
        }
        let result = vision
            .filter(|detection| detection.evidence == Evidence::Visual)
            // A repeated outcome banner can be shown while the old HUD is still visible.
            .or(text.filter(|detection| {
                matches!(
                    detection.situation,
                    Situation::Victory | Situation::Recovery
                )
            }))
            .or(vision)
            .or(text)
            .or_else(|| {
                fallback.and(self.motion).map(|situation| Detection {
                    situation,
                    evidence: Evidence::Motion,
                })
            })
            .or(self.game_baseline(now));
        self.last_visual_decision = result.filter(|detection| detection.evidence.confirmed());
        result
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn local_match_baseline_is_provisional_and_expires_without_pixel_capture() {
        let mut tracker = Tracker::default();
        let now = Instant::now();
        let baseline = GameSignal {
            situation: Situation::Traversal,
            observed_at: now,
            expires_at: now + Duration::from_millis(1500),
        };
        for offset in [0, 500, 1000] {
            let tick = now + Duration::from_millis(offset);
            tracker.observe_game_baseline(tick, Some(baseline));
            let decision = tracker
                .update_after_capture(tick, None, None, None, CaptureState::Missing)
                .unwrap();
            assert_eq!(decision.situation, Situation::Traversal);
            assert_eq!(decision.evidence, Evidence::GameBaseline);
            assert!(!decision.evidence.confirmed());
            let live = tracker.live_observation(tick).unwrap();
            assert!(live.provisional);
            assert_eq!(live.detection, decision);
        }
        let expired = now + Duration::from_millis(1500);
        tracker.observe_game_baseline(expired, Some(baseline));
        assert_eq!(
            tracker.update_after_capture(expired, None, None, None, CaptureState::Missing),
            None
        );
        assert!(tracker.live_observation(expired).is_none());
    }

    #[test]
    fn a_local_baseline_does_not_overwrite_current_screen_phases_or_outcomes() {
        let now = Instant::now();
        for phase in [
            Situation::Menu,
            Situation::Dialogue,
            Situation::Planning,
            Situation::Victory,
            Situation::Defeat,
        ] {
            let mut tracker = Tracker::default();
            tracker.observe_text_at(now, now, HudText::Scene(phase));
            let first = tracker
                .update_after_capture(now, None, Some(None), None, CaptureState::Fresh)
                .unwrap();
            assert_eq!(first.situation, phase);
            let later = now + Duration::from_millis(500);
            tracker.observe_game_baseline(
                later,
                Some(GameSignal {
                    situation: Situation::Traversal,
                    observed_at: later,
                    expires_at: later + Duration::from_millis(1500),
                }),
            );
            assert_eq!(
                tracker
                    .update_after_capture(later, None, None, None, CaptureState::Missing)
                    .unwrap()
                    .situation,
                phase
            );
            if phase.is_outcome() {
                let late = later + Duration::from_secs(6);
                tracker.observe_game_baseline(
                    late,
                    Some(GameSignal {
                        situation: Situation::Traversal,
                        observed_at: late,
                        expires_at: late + Duration::from_millis(1500),
                    }),
                );
                assert!(
                    tracker
                        .update_after_capture(late, None, None, None, CaptureState::Missing)
                        .is_none_or(|decision| decision.evidence != Evidence::GameBaseline)
                );
            }
        }
    }

    #[test]
    fn verified_revival_supersedes_an_older_respawn_text_during_a_capture_gap() {
        let now = Instant::now();
        for capture in [CaptureState::Fresh, CaptureState::Missing] {
            let mut tracker = Tracker::default();
            tracker.observe_text_at(now, now, HudText::Scene(Situation::Respawning));
            tracker.update_after_capture(now, None, Some(None), None, CaptureState::Fresh);
            let revived = now + Duration::from_millis(500);
            let signal = GameSignal {
                situation: Situation::Recovery,
                observed_at: revived,
                expires_at: revived + Duration::from_millis(2500),
            };
            tracker.observe_game_signal(revived, Some(signal));
            assert_eq!(
                tracker.update_after_capture(revived, None, None, None, capture),
                Some(signal.detection())
            );
            assert_eq!(
                tracker.live_observation(revived).unwrap().detection,
                signal.detection()
            );
        }
    }

    #[test]
    fn fresh_local_game_signal_survives_pixel_failure_without_renewing_its_expiry() {
        let mut tracker = Tracker::default();
        let now = Instant::now();
        let signal = GameSignal {
            situation: Situation::Combat,
            observed_at: now,
            expires_at: now + Duration::from_secs(2),
        };
        for millis in [0, 500, 1_750] {
            let tick = now + Duration::from_millis(millis);
            tracker.observe_game_signal(tick, Some(signal));
            assert_eq!(
                tracker.update_after_capture(tick, None, None, None, CaptureState::Missing),
                Some(signal.detection())
            );
            assert_eq!(tracker.current_observation(tick), Some(signal.detection()));
            assert_eq!(
                tracker.live_observation(tick).unwrap().detection.evidence,
                Evidence::GameData
            );
        }
        let expired = now + Duration::from_secs(2);
        tracker.observe_game_signal(expired, Some(signal));
        assert_eq!(
            tracker.update_after_capture(expired, None, None, None, CaptureState::Missing),
            None
        );
        assert_eq!(tracker.live_observation(expired), None);
    }

    #[test]
    fn explicit_screen_phases_override_local_combat_and_outcomes_block_old_match_data() {
        let now = Instant::now();
        for phase in [
            Situation::Loading,
            Situation::Menu,
            Situation::ReadyCheck,
            Situation::Victory,
            Situation::Defeat,
        ] {
            let mut tracker = Tracker::default();
            let signal = GameSignal {
                situation: Situation::Combat,
                observed_at: now,
                expires_at: now + Duration::from_secs(7),
            };
            tracker.observe_game_signal(now, Some(signal));
            tracker.observe_text_at(now, now, HudText::Scene(phase));
            let result = tracker
                .update_after_capture(now, None, Some(None), None, CaptureState::Fresh)
                .unwrap();
            assert_eq!(result.situation, phase);
            assert_eq!(result.evidence, Evidence::Text);
            if phase.is_outcome() {
                let later = now + Duration::from_secs(5);
                tracker.observe_game_signal(later, Some(signal));
                assert!(
                    tracker
                        .update_after_capture(later, None, None, None, CaptureState::Missing)
                        .is_none_or(|reading| reading.evidence != Evidence::GameData)
                );
            }
        }
    }

    #[test]
    fn local_death_is_immediate_and_old_or_future_signals_cannot_replace_it() {
        let now = Instant::now();
        let mut tracker = Tracker::default();
        let death = GameSignal {
            situation: Situation::Death,
            observed_at: now,
            expires_at: now + Duration::from_secs(1),
        };
        tracker.observe_game_signal(now, Some(death));
        assert_eq!(
            tracker.update_after_capture(now, None, None, None, CaptureState::Missing),
            Some(death.detection())
        );
        tracker.observe_game_signal(
            now,
            Some(GameSignal {
                situation: Situation::Combat,
                observed_at: now - Duration::from_millis(500),
                expires_at: now + Duration::from_secs(1),
            }),
        );
        assert_eq!(tracker.current_observation(now), Some(death.detection()));
        tracker.observe_game_signal(
            now,
            Some(GameSignal {
                situation: Situation::Combat,
                observed_at: now + Duration::from_secs(1),
                expires_at: now + Duration::from_secs(2),
            }),
        );
        assert_eq!(tracker.current_observation(now), None);
        tracker.observe_game_signal(now, Some(death));
        assert_eq!(tracker.current_observation(now), None);
    }

    #[test]
    fn shared_emulator_chooses_the_most_specific_window_title_match() {
        let keys = [
            profile_key("EMU.EXE|Pocket").unwrap(),
            profile_key("Emu.exe | Pocket Red").unwrap(),
            profile_key("emu.exe | Sonic").unwrap(),
            profile_key("emu2.exe | Pocket Red").unwrap(),
        ];
        assert_eq!(
            matching_profile(keys.iter(), "emu.exe", "Emu - POCKET RED"),
            Some("emu.exe|pocket red")
        );
        assert_eq!(
            matching_profile(keys.iter(), "emu.exe", "Sonic Adventure"),
            Some("emu.exe|sonic")
        );
        assert_eq!(
            matching_profile(keys.iter(), "emu.exe", "Starting application"),
            None
        );
        assert!(profile_key("one.exe, two.exe | Sonic").is_none());
    }

    #[test]
    fn visible_health_overrides_motion_and_has_a_recovery_band() {
        let mut tracker = Tracker::default();
        let now = Instant::now();
        for (health, expected) in [
            (0.75, Situation::Exploration),
            (0.28, Situation::LowHealth),
            (0.35, Situation::LowHealth),
            (0.50, Situation::Exploration),
            (0.0, Situation::Death),
        ] {
            let outcome = tracker.update(now, Some(health), None, Some(Situation::Exploration));
            assert_eq!(outcome.unwrap().situation, expected);
        }
        assert!(tracker.update(now, None, None, None).is_none());
    }

    #[test]
    fn slow_boss_is_detected_and_occlusion_expires() {
        let mut tracker = Tracker::default();
        let now = Instant::now();
        let visual = || {
            Some(Some(Detection {
                situation: Situation::Boss,
                evidence: Evidence::Hud,
            }))
        };
        let fallback = Some(Situation::Exploration);
        assert_eq!(
            tracker
                .update(now, None, visual(), fallback)
                .unwrap()
                .situation,
            Situation::Exploration
        );
        assert_eq!(
            tracker
                .update(now + Duration::from_millis(250), None, visual(), fallback)
                .unwrap()
                .evidence,
            Evidence::Hud
        );
        assert_eq!(
            tracker
                .update(now + Duration::from_secs(1), None, Some(None), fallback)
                .unwrap()
                .situation,
            Situation::Boss
        );
        assert_eq!(
            tracker
                .update(now + Duration::from_secs(3), None, Some(None), fallback)
                .unwrap()
                .situation,
            Situation::Exploration
        );
    }

    const BOSS: Detection = Detection {
        situation: Situation::Boss,
        evidence: Evidence::Hud,
    };

    #[test]
    fn a_missing_visual_cue_ends_the_live_reading_without_changing_the_music_hold() {
        for detection in [
            BOSS,
            Detection {
                situation: Situation::LowHealth,
                evidence: Evidence::Hud,
            },
            Detection {
                evidence: Evidence::Visual,
                ..BOSS
            },
        ] {
            let mut tracker = Tracker::default();
            let started = Instant::now();
            let fallback = Some(Situation::Exploration);
            for ms in [0, 250, 500, 750] {
                tracker.update(
                    started + Duration::from_millis(ms),
                    None,
                    Some(Some(detection)),
                    fallback,
                );
            }
            assert_eq!(
                tracker.current_observation(started + Duration::from_millis(750)),
                Some(detection)
            );
            let missing = started + Duration::from_secs(1);
            assert_eq!(
                tracker.update(missing, None, Some(None), fallback),
                Some(detection)
            );
            assert_eq!(tracker.current_observation(missing), None);
            let motion_only = missing + Duration::from_millis(250);
            assert_eq!(
                tracker.update(motion_only, None, None, fallback),
                Some(detection)
            );
            assert_eq!(tracker.current_observation(motion_only), None);
            let gap = motion_only + Duration::from_millis(250);
            assert_eq!(
                tracker.update(gap, None, None, None),
                Some(Detection {
                    evidence: Evidence::Held,
                    ..detection
                })
            );
            assert_eq!(tracker.current_observation(gap), None);
        }
    }

    #[test]
    fn a_different_visual_candidate_does_not_refresh_the_previous_live_scene() {
        let mut tracker = Tracker::default();
        let started = Instant::now();
        let fallback = Some(Situation::Traversal);
        tracker.update(started, None, Some(Some(BOSS)), fallback);
        tracker.update(
            started + VISUAL_CONFIRMATION,
            None,
            Some(Some(BOSS)),
            fallback,
        );
        let now = started + Duration::from_millis(250);
        let different = Detection {
            situation: Situation::LowHealth,
            evidence: Evidence::Hud,
        };
        assert_eq!(
            tracker.update(now, None, Some(Some(different)), fallback),
            Some(BOSS)
        );
        assert_eq!(tracker.current_observation(now), None);
    }

    #[test]
    fn missing_and_contradictory_text_stop_live_labels_before_the_music_hold_expires() {
        let mut tracker = Tracker::default();
        let started = Instant::now();
        let fallback = Some(Situation::Traversal);
        let reading = HudText::Scene(Situation::Boss);
        let detection = Detection {
            evidence: Evidence::Text,
            ..BOSS
        };
        for ms in [0, 750] {
            let now = started + Duration::from_millis(ms);
            tracker.observe_text(now, reading);
            tracker.update(now, None, Some(None), fallback);
        }
        assert_eq!(
            tracker.current_observation(started + Duration::from_millis(750)),
            Some(detection)
        );
        let missed = started + Duration::from_secs(1);
        tracker.observe_text(missed, HudText::Unknown);
        assert_eq!(tracker.current_observation(missed), None);
        assert_eq!(
            tracker.update(missed, None, Some(None), fallback),
            Some(detection)
        );
        let renewed = missed + Duration::from_millis(250);
        tracker.observe_text(renewed, reading);
        tracker.update(renewed, None, Some(None), fallback);
        assert_eq!(tracker.current_observation(renewed), Some(detection));
        let different = renewed + Duration::from_millis(250);
        tracker.observe_text(different, HudText::Scene(Situation::Victory));
        let victory = Detection {
            situation: Situation::Victory,
            evidence: Evidence::Text,
        };
        assert_eq!(
            tracker.update(different, None, Some(None), fallback),
            Some(victory)
        );
        assert_eq!(tracker.current_observation(different), Some(victory));
        let menu = different + Duration::from_millis(250);
        tracker.observe_text(menu, HudText::Inactive);
        assert_eq!(tracker.current_observation(menu), None);
        assert_eq!(tracker.update(menu, None, Some(None), fallback), None);
        assert_eq!(tracker.current_observation(menu), None);
    }

    #[test]
    fn fresh_frames_do_not_renew_an_old_text_observation() {
        let mut tracker = Tracker::default();
        let started = Instant::now();
        let fallback = Some(Situation::Traversal);
        let detection = Detection {
            evidence: Evidence::Text,
            ..BOSS
        };
        for ms in [0, 750] {
            let now = started + Duration::from_millis(ms);
            tracker.observe_text(now, HudText::Scene(Situation::Boss));
            tracker.update(now, None, Some(None), fallback);
        }
        for ms in (1_000..=4_000).step_by(250) {
            let now = started + Duration::from_millis(ms);
            assert_eq!(
                tracker.update(now, None, Some(None), fallback),
                Some(detection)
            );
            assert_eq!(
                tracker.current_observation(now),
                (ms < 3_750).then_some(detection)
            );
        }
    }

    #[test]
    fn a_health_reading_needs_current_valid_input_and_cannot_survive_a_menu() {
        let mut tracker = Tracker::default();
        let started = Instant::now();
        let low = Detection {
            situation: Situation::LowHealth,
            evidence: Evidence::Health,
        };
        assert_eq!(tracker.update(started, Some(0.2), None, None), Some(low));
        assert_eq!(tracker.current_observation(started), Some(low));
        assert_eq!(tracker.current_observation(started + MAX_CAPTURE_GAP), None);
        let missing = started + Duration::from_millis(250);
        assert_eq!(tracker.update(missing, None, None, None), None);
        assert_eq!(tracker.current_observation(missing), None);
        let invalid = missing + Duration::from_millis(250);
        assert_eq!(tracker.update(invalid, Some(f32::NAN), None, None), None);
        assert_eq!(tracker.current_observation(invalid), None);
        let resumed = invalid + Duration::from_millis(250);
        assert_eq!(
            tracker.update(resumed, Some(0.2), Some(None), None),
            Some(low)
        );
        assert_eq!(tracker.current_observation(resumed), Some(low));
        let menu = resumed + Duration::from_millis(250);
        tracker.observe_text(menu, HudText::Inactive);
        assert_eq!(
            tracker.update(menu, Some(0.2), Some(None), Some(Situation::Combat)),
            None
        );
        assert_eq!(tracker.current_observation(menu), None);
    }

    #[test]
    fn live_motion_waits_for_the_current_input_to_support_the_stabilized_scene() {
        let mut tracker = Tracker::default();
        let started = Instant::now();
        let calm = Detection {
            situation: Situation::Exploration,
            evidence: Evidence::Motion,
        };
        assert_eq!(
            tracker.update(started, None, None, Some(calm.situation)),
            Some(calm)
        );
        assert_eq!(tracker.current_observation(started), Some(calm));
        for ms in (250..=3_000).step_by(250) {
            let now = started + Duration::from_millis(ms);
            assert_eq!(
                tracker.update(now, None, None, Some(Situation::Combat)),
                Some(calm)
            );
            assert_eq!(tracker.current_observation(now), None);
        }
        let now = started + Duration::from_millis(3_250);
        let combat = Detection {
            situation: Situation::Combat,
            evidence: Evidence::Motion,
        };
        assert_eq!(
            tracker.update(now, None, None, Some(combat.situation)),
            Some(combat)
        );
        assert_eq!(tracker.current_observation(now), Some(combat));
        assert_eq!(tracker.current_observation(now + MAX_CAPTURE_GAP), None);
    }

    #[test]
    fn intermittent_text_ocr_can_confirm_a_scene_and_two_misses_release_it() {
        let mut tracker = Tracker::default();
        let started = Instant::now();
        let fallback = Some(Situation::Traversal);
        let lap = HudText::Scene(Situation::RacePressure);
        for ms in (0..=12_500).step_by(250) {
            let now = started + Duration::from_millis(ms);
            match ms {
                0 | 3_000 | 7_000 => tracker.observe_text(now, lap),
                1_500 | 4_500 | 9_000 | 11_000 => tracker.observe_text(now, HudText::Unknown),
                _ => {}
            }
            let expected = if (3_000..12_250).contains(&ms) {
                Situation::RacePressure
            } else {
                Situation::Traversal
            };
            assert_eq!(
                tracker.update(now, None, None, fallback).unwrap().situation,
                expected,
                "At {ms} ms"
            );
        }
    }

    #[test]
    fn two_unknowns_invalidate_a_candidate_and_one_unknown_does_not_extend_a_scene() {
        let mut tracker = Tracker::default();
        let started = Instant::now();
        let fallback = Some(Situation::Traversal);
        let boss = HudText::Scene(Situation::Boss);
        for ms in (0..=16_000).step_by(250) {
            let now = started + Duration::from_millis(ms);
            match ms {
                0 | 4_500 | 6_000 => tracker.observe_text(now, boss),
                1_500 | 3_000 | 14_000 => tracker.observe_text(now, HudText::Unknown),
                _ => {}
            }
            let expected = if (6_000..16_000).contains(&ms) {
                Situation::Boss
            } else {
                Situation::Traversal
            };
            assert_eq!(
                tracker.update(now, None, None, fallback).unwrap().situation,
                expected,
                "At {ms} ms"
            );
        }
    }

    #[test]
    fn visual_low_health_rejects_a_short_flash_then_confirms_a_persistent_vignette() {
        let mut tracker = Tracker::default();
        let started = Instant::now();
        let fallback = Some(Situation::Traversal);
        let warning = Detection {
            situation: Situation::LowHealth,
            evidence: Evidence::Hud,
        };
        for ms in (0..=2_000).step_by(250) {
            let now = started + Duration::from_millis(ms);
            let appears = ms <= 500 || ms >= 1_000;
            let sample = Some(appears.then_some(warning));
            let expected = if ms >= 1_750 {
                Situation::LowHealth
            } else {
                Situation::Traversal
            };
            assert_eq!(
                tracker
                    .update(now, None, sample, fallback)
                    .unwrap()
                    .situation,
                expected
            );
        }
    }

    #[test]
    fn one_visual_sample_and_one_text_reading_can_confirm_the_same_cue() {
        for text_first in [true, false] {
            let mut tracker = Tracker::default();
            let first = Instant::now();
            let second = first + Duration::from_millis(250);
            let text = HudText::Scene(Situation::Boss);
            let fallback = Some(Situation::Traversal);
            let sample = Some(Some(BOSS));
            if text_first {
                tracker.observe_text(first, text);
                assert_eq!(
                    tracker
                        .update(first, None, None, fallback)
                        .unwrap()
                        .evidence,
                    Evidence::Motion
                );
                assert_eq!(tracker.update(second, None, sample, fallback), Some(BOSS));
            } else {
                assert_eq!(
                    tracker
                        .update(first, None, sample, fallback)
                        .unwrap()
                        .evidence,
                    Evidence::Motion
                );
                tracker.observe_text(second, text);
                assert_eq!(tracker.update(second, None, None, fallback), Some(BOSS));
            }
        }
    }

    #[test]
    fn precise_hud_survives_generic_text_but_a_current_outcome_replaces_it() {
        let mut tracker = Tracker::default();
        let started = Instant::now();
        let fallback = Some(Situation::Traversal);
        for ms in [0, 800] {
            let now = started + Duration::from_millis(ms);
            tracker.observe_text(now, HudText::Scene(Situation::Combat));
            tracker.update(now, None, Some(Some(BOSS)), fallback);
        }
        let now = started + Duration::from_secs(1);
        assert_eq!(
            tracker.update(now, None, Some(Some(BOSS)), fallback),
            Some(BOSS)
        );

        for (ms, expected) in [(1_350, Situation::Victory), (2_100, Situation::Victory)] {
            let now = started + Duration::from_millis(ms);
            tracker.observe_text(now, HudText::Scene(Situation::Victory));
            assert_eq!(
                tracker
                    .update(now, None, Some(Some(BOSS)), fallback)
                    .unwrap()
                    .situation,
                expected
            );
        }
    }

    #[test]
    fn inactive_menu_ignores_motion_and_clears_old_cues() {
        let mut tracker = Tracker::default();
        let started = Instant::now();
        let fallback = Some(Situation::Combat);
        for ms in [0, 250] {
            let now = started + Duration::from_millis(ms);
            tracker.update(now, None, Some(Some(BOSS)), fallback);
        }
        let now = started + Duration::from_millis(500);
        tracker.observe_text(now, HudText::Inactive);
        assert_eq!(tracker.update(now, None, Some(Some(BOSS)), fallback), None);
        assert!(tracker.inactive(now));
        let now = started + Duration::from_millis(1_150);
        tracker.observe_text(now, HudText::Unknown);
        assert_eq!(tracker.update(now, None, Some(Some(BOSS)), fallback), None);
        let now = started + Duration::from_millis(2_050);
        assert_eq!(tracker.update(now, None, Some(Some(BOSS)), fallback), None);
        let now = started + Duration::from_millis(2_500);
        assert!(!tracker.inactive(now));
        assert_eq!(
            tracker
                .update(now, None, Some(Some(BOSS)), fallback)
                .unwrap()
                .situation,
            Situation::Traversal
        );
        assert_eq!(
            tracker.update(
                now + Duration::from_millis(250),
                None,
                Some(Some(BOSS)),
                fallback
            ),
            Some(BOSS)
        );
    }

    #[test]
    fn blackout_holds_a_recognized_scene_then_stops_guessing() {
        let mut tracker = Tracker::default();
        let started = Instant::now();
        let fallback = Some(Situation::Exploration);
        for (ms, sample) in [
            (0, Some(BOSS)),
            (250, Some(BOSS)),
            (1_250, None),
            (2_250, None),
        ] {
            let now = started + Duration::from_millis(ms);
            tracker.update(now, None, Some(sample), fallback);
        }

        let hidden = started + Duration::from_millis(2_900);
        assert_eq!(
            tracker.update(hidden, None, None, None),
            Some(Detection {
                evidence: Evidence::Held,
                ..BOSS
            })
        );
        let hidden = started + Duration::from_millis(3_600);
        assert_eq!(tracker.update(hidden, None, None, None), None);
        let now = started + Duration::from_millis(3_850);
        assert_eq!(
            tracker
                .update(now, None, Some(Some(BOSS)), fallback)
                .unwrap()
                .situation,
            Situation::Exploration
        );
    }

    #[test]
    fn motion_debounces_a_pan_and_waits_longer_to_drop_intensity() {
        let mut tracker = Tracker::default();
        let started = Instant::now();
        let mut motion = |quarter: u64, situation| {
            let now = started + Duration::from_millis(quarter * 250);
            tracker
                .update(now, None, None, Some(situation))
                .unwrap()
                .situation
        };
        for tick in 0..8 {
            assert_eq!(motion(tick, Situation::Combat), Situation::Traversal);
        }
        assert_eq!(motion(8, Situation::Traversal), Situation::Traversal);
        for tick in 9..21 {
            assert_eq!(motion(tick, Situation::Combat), Situation::Traversal);
        }
        assert_eq!(motion(21, Situation::Combat), Situation::Combat);

        for tick in 22..42 {
            assert_eq!(motion(tick, Situation::Exploration), Situation::Combat);
        }
        assert_eq!(motion(42, Situation::Exploration), Situation::Exploration);
    }

    #[test]
    fn first_fresh_text_updates_the_live_estimate_before_music_confirmation() {
        let mut tracker = Tracker::default();
        let started = Instant::now();
        let boss = Detection {
            situation: Situation::Boss,
            evidence: Evidence::Text,
        };
        for ms in (0..=2_750).step_by(250) {
            let now = started + Duration::from_millis(ms);
            if ms == 1_250 {
                tracker.observe_text_at(now, started, HudText::Scene(Situation::Boss));
            }
            if ms == 2_750 {
                tracker.observe_text_at(
                    now,
                    started + Duration::from_millis(1_500),
                    HudText::Scene(Situation::Boss),
                );
            }
            let music = tracker.update(now, None, Some(None), Some(Situation::Traversal));
            if (1_250..2_750).contains(&ms) {
                assert_eq!(music.unwrap().situation, Situation::Traversal);
                assert_eq!(
                    tracker.live_observation(now),
                    Some(LiveObservation {
                        detection: boss,
                        provisional: true,
                    })
                );
            }
            if ms == 2_750 {
                assert_eq!(music, Some(boss));
                assert_eq!(
                    tracker.live_observation(now),
                    Some(LiveObservation {
                        detection: boss,
                        provisional: false,
                    })
                );
            }
        }
    }

    #[test]
    fn a_brief_visual_flash_is_only_an_estimate_and_does_not_change_the_music() {
        let mut tracker = Tracker::default();
        let now = Instant::now();
        let low = Detection {
            situation: Situation::LowHealth,
            evidence: Evidence::Hud,
        };
        let music = tracker.update(now, None, Some(Some(low)), Some(Situation::Traversal));
        assert_eq!(music.unwrap().situation, Situation::Traversal);
        assert_eq!(
            tracker.live_observation(now),
            Some(LiveObservation {
                detection: low,
                provisional: true,
            })
        );
        let later = now + Duration::from_millis(250);
        let music = tracker.update(later, None, Some(None), Some(Situation::Traversal));
        assert_eq!(music.unwrap().situation, Situation::Traversal);
        assert_eq!(
            tracker.live_observation(later),
            Some(LiveObservation {
                detection: Detection {
                    situation: Situation::Traversal,
                    evidence: Evidence::Motion
                },
                provisional: true,
            })
        );
    }

    #[test]
    fn motion_estimate_is_immediate_while_audio_still_rejects_a_short_camera_pan() {
        let mut tracker = Tracker::default();
        let now = Instant::now();
        tracker.update(now, None, None, Some(Situation::Exploration));
        for ms in [250, 500, 750] {
            let time = now + Duration::from_millis(ms);
            let music = tracker.update(time, None, None, Some(Situation::Combat));
            assert_eq!(music.unwrap().situation, Situation::Exploration);
            assert_eq!(
                tracker.live_observation(time),
                Some(LiveObservation {
                    detection: Detection {
                        situation: Situation::Combat,
                        evidence: Evidence::Motion
                    },
                    provisional: true,
                })
            );
        }
        let time = now + Duration::from_secs(1);
        assert_eq!(
            tracker
                .update(time, None, None, Some(Situation::Exploration))
                .unwrap()
                .situation,
            Situation::Exploration,
        );
        assert_eq!(
            tracker.live_observation(time).unwrap().detection.situation,
            Situation::Exploration
        );
    }

    #[test]
    fn requeue_and_loading_restore_automatic_hud_detection_without_a_health_api() {
        let mut tracker = Tracker::default();
        let started = Instant::now();
        for (index, situation) in [
            Situation::Victory,
            Situation::Results,
            Situation::Waiting,
            Situation::Loading,
        ]
        .into_iter()
        .enumerate()
        {
            for offset in [0, 250, 500, 750] {
                let now = started + Duration::from_millis(index as u64 * 1_000 + offset);
                if offset == 0 {
                    tracker.observe_text(now, HudText::Scene(situation));
                }
                assert_eq!(
                    tracker
                        .update(now, None, Some(Some(BOSS)), Some(Situation::Combat))
                        .unwrap()
                        .situation,
                    situation
                );
            }
        }
        let resumed = started + Duration::from_secs(4);
        tracker.observe_text(resumed, HudText::Unknown);
        for ms in (4_000..=5_750).step_by(250) {
            let now = started + Duration::from_millis(ms);
            tracker.update(now, None, Some(Some(BOSS)), Some(Situation::Exploration));
        }
        let now = started + Duration::from_millis(5_750);
        assert_eq!(tracker.current_observation(now), Some(BOSS));
        assert_eq!(tracker.live_observation(now).unwrap().detection, BOSS);
    }

    #[test]
    fn a_finished_match_does_not_revert_to_a_lingering_custom_death_cue() {
        for situation in [
            Situation::Downed,
            Situation::Death,
            Situation::Respawning,
            Situation::Spectating,
        ] {
            let mut tracker = Tracker::default();
            let started = Instant::now();
            let lingering = Detection {
                situation,
                evidence: Evidence::Visual,
            };
            tracker.observe_text(started, HudText::Scene(Situation::Victory));
            for ms in (0..=6_000).step_by(250) {
                let now = started + Duration::from_millis(ms);
                if ms == 2_000 {
                    tracker.observe_text(now, HudText::Unknown);
                }
                let music = tracker.update(
                    now,
                    Some(0.0),
                    Some(Some(lingering)),
                    Some(Situation::Exploration),
                );
                assert!(music.is_none_or(|cue| cue.situation != situation));
                assert!(
                    tracker
                        .live_observation(now)
                        .is_none_or(|live| live.detection.situation != situation)
                );
                if ms < 2_000 {
                    assert_eq!(music.unwrap().situation, Situation::Victory);
                    assert_eq!(
                        tracker.live_observation(now).unwrap().detection.situation,
                        Situation::Victory
                    );
                }
            }
        }
    }

    #[test]
    fn confirmed_queue_clears_previous_match_health_and_resumes_from_fresh_gameplay() {
        let mut tracker = Tracker::default();
        let started = Instant::now();
        for ms in (0..=1_250).step_by(250) {
            tracker.update(
                started + Duration::from_millis(ms),
                Some(0.2),
                Some(Some(BOSS)),
                Some(Situation::Combat),
            );
        }
        let now = started + Duration::from_millis(1_500);
        tracker.observe_text_at(
            now,
            started + Duration::from_millis(500),
            HudText::Scene(Situation::Waiting),
        );
        let waiting = Detection {
            situation: Situation::Waiting,
            evidence: Evidence::Text,
        };
        for ms in (1_500..=2_500).step_by(250) {
            let now = started + Duration::from_millis(ms);
            assert_eq!(
                tracker.update(now, Some(0.2), Some(Some(BOSS)), Some(Situation::Combat)),
                Some(waiting),
            );
            assert_eq!(
                tracker.live_observation(now),
                Some(LiveObservation {
                    detection: waiting,
                    provisional: false,
                })
            );
        }
        let now = started + Duration::from_millis(2_750);
        tracker.observe_text_at(
            now,
            started + Duration::from_millis(2_000),
            HudText::Scene(Situation::Combat),
        );
        let music = tracker.update(now, None, Some(None), Some(Situation::Combat));
        assert_eq!(music.unwrap().situation, Situation::Traversal);
        assert_eq!(
            tracker.live_observation(now),
            Some(LiveObservation {
                detection: Detection {
                    situation: Situation::Combat,
                    evidence: Evidence::Text
                },
                provisional: true,
            })
        );
        let now = started + Duration::from_millis(3_250);
        tracker.observe_text_at(
            now,
            started + Duration::from_millis(2_750),
            HudText::Scene(Situation::Combat),
        );
        assert_eq!(
            tracker.update(now, None, Some(None), Some(Situation::Combat)),
            Some(Detection {
                situation: Situation::Combat,
                evidence: Evidence::Text,
            })
        );
        assert!(!tracker.live_observation(now).unwrap().provisional);
    }

    #[test]
    fn waiting_expires_from_capture_time_and_a_slow_result_cannot_restart_it() {
        let mut tracker = Tracker::default();
        let captured = Instant::now();
        let received = captured + Duration::from_secs(2);
        tracker.observe_text_at(received, captured, HudText::Scene(Situation::Waiting));
        for ms in (2_000..3_000).step_by(250) {
            let now = captured + Duration::from_millis(ms);
            assert_eq!(
                tracker
                    .update(now, None, Some(None), Some(Situation::Combat))
                    .unwrap()
                    .situation,
                Situation::Waiting,
            );
            assert_eq!(
                tracker.live_observation(now).unwrap().detection.situation,
                Situation::Waiting
            );
        }
        let now = captured + PHASE_HOLD;
        let music = tracker.update(now, None, Some(None), Some(Situation::Combat));
        assert_eq!(music.unwrap().situation, Situation::Traversal);
        assert_ne!(
            tracker.live_observation(now).unwrap().detection.situation,
            Situation::Waiting
        );
        tracker.observe_text_at(
            now + Duration::from_millis(250),
            captured,
            HudText::Scene(Situation::Waiting),
        );
        assert_ne!(
            tracker
                .update(
                    now + Duration::from_millis(250),
                    None,
                    Some(None),
                    Some(Situation::Combat)
                )
                .unwrap()
                .situation,
            Situation::Waiting
        );
        let mut fresh_tracker = Tracker::default();
        fresh_tracker.observe_text_at(now, captured, HudText::Scene(Situation::Waiting));
        assert_ne!(
            fresh_tracker
                .update(now, None, Some(None), Some(Situation::Combat))
                .unwrap()
                .situation,
            Situation::Waiting
        );
    }

    #[test]
    fn an_unknown_queue_reading_ends_its_live_label_and_shortens_its_music_hold() {
        let mut tracker = Tracker::default();
        let started = Instant::now();
        tracker.observe_text(started, HudText::Scene(Situation::Waiting));
        tracker.update(started, None, Some(None), Some(Situation::Combat));
        let missed = started + Duration::from_millis(500);
        tracker.observe_text_at(
            missed,
            started + Duration::from_millis(250),
            HudText::Unknown,
        );
        assert_eq!(
            tracker
                .update(missed, None, Some(None), Some(Situation::Combat))
                .unwrap()
                .situation,
            Situation::Waiting
        );
        assert_eq!(tracker.live_observation(missed), None);
        for ms in [750, 1_000, 1_250, 1_500] {
            tracker.update(
                started + Duration::from_millis(ms),
                None,
                Some(None),
                Some(Situation::Combat),
            );
        }
        let expires = missed + TEXT_CONTRADICTION_HOLD;
        assert_ne!(
            tracker
                .update(expires, None, Some(None), Some(Situation::Combat))
                .unwrap()
                .situation,
            Situation::Waiting
        );
    }

    #[test]
    fn old_or_future_text_does_not_replace_a_newer_queue_observation() {
        let mut tracker = Tracker::default();
        let started = Instant::now();
        let captured = started + Duration::from_millis(500);
        let received = started + Duration::from_millis(750);
        tracker.observe_text_at(received, captured, HudText::Scene(Situation::Waiting));
        tracker.update(received, None, Some(None), Some(Situation::Traversal));
        let now = started + Duration::from_secs(1);
        for old in [started, captured, now + Duration::from_secs(1)] {
            tracker.observe_text_at(now, old, HudText::Scene(Situation::Boss));
            assert_eq!(
                tracker
                    .update(now, None, Some(None), Some(Situation::Traversal))
                    .unwrap()
                    .situation,
                Situation::Waiting
            );
        }
        assert_eq!(
            tracker.live_observation(now).unwrap().detection.situation,
            Situation::Waiting
        );
    }

    #[test]
    fn a_source_reset_or_menu_clears_waiting_and_does_not_carry_it_to_another_game() {
        let mut tracker = Tracker::default();
        let started = Instant::now();
        tracker.observe_text(started, HudText::Scene(Situation::Waiting));
        tracker.update(started, None, Some(None), Some(Situation::Combat));
        assert_eq!(
            tracker
                .live_observation(started)
                .unwrap()
                .detection
                .situation,
            Situation::Waiting
        );
        tracker = Tracker::default();
        let changed = started + Duration::from_millis(250);
        assert_eq!(tracker.live_observation(changed), None);
        assert_eq!(
            tracker
                .update(changed, None, Some(None), Some(Situation::Exploration))
                .unwrap()
                .situation,
            Situation::Exploration
        );
        let queue = changed + Duration::from_millis(250);
        tracker.observe_text(queue, HudText::Scene(Situation::Waiting));
        tracker.update(queue, None, Some(None), Some(Situation::Combat));
        let menu = queue + Duration::from_millis(250);
        tracker.observe_text(menu, HudText::Inactive);
        assert_eq!(
            tracker.update(menu, Some(0.2), Some(Some(BOSS)), Some(Situation::Combat)),
            None
        );
        assert_eq!(tracker.live_observation(menu), None);
    }

    #[test]
    fn queue_live_reading_survives_throttled_ticks_at_playback_cadence() {
        let mut tracker = Tracker::default();
        let started = Instant::now();
        tracker.observe_text(started, HudText::Scene(Situation::Waiting));
        let waiting = Detection {
            situation: Situation::Waiting,
            evidence: Evidence::Text,
        };
        for ms in (0..=2_000).step_by(125) {
            let now = started + Duration::from_millis(ms);
            let fresh = ms % 250 == 0;
            assert_eq!(
                tracker.update_after_capture(
                    now,
                    None,
                    fresh.then_some(None),
                    None,
                    if fresh {
                        CaptureState::Fresh
                    } else {
                        CaptureState::Throttled
                    },
                ),
                Some(waiting),
            );
            assert_eq!(
                tracker.live_observation(now),
                Some(LiveObservation {
                    detection: waiting,
                    provisional: false
                }),
            );
            assert_eq!(
                tracker.text_observation,
                Some((Situation::Waiting, started))
            );
        }

        let missed = started + Duration::from_millis(2_125);
        tracker.observe_text_at(missed, started + Duration::from_secs(2), HudText::Unknown);
        tracker.update_after_capture(missed, None, None, None, CaptureState::Throttled);
        assert_eq!(tracker.live_observation(missed), None);
    }

    #[test]
    fn missing_capture_invalidates_live_text_and_older_in_flight_reads() {
        let mut tracker = Tracker::default();
        let started = Instant::now();
        tracker.observe_text(started, HudText::Scene(Situation::Waiting));
        tracker.update_after_capture(started, None, Some(None), None, CaptureState::Fresh);
        assert!(tracker.live_observation(started).is_some());

        let failed = started + Duration::from_millis(250);
        let held = tracker.update_after_capture(failed, None, None, None, CaptureState::Missing);
        assert_eq!(held.unwrap().evidence, Evidence::Held);
        assert_eq!(tracker.live_observation(failed), None);
        let skipped = failed + Duration::from_millis(125);
        tracker.update_after_capture(skipped, None, None, None, CaptureState::Throttled);
        assert_eq!(tracker.live_observation(skipped), None);

        let resumed = failed + Duration::from_millis(250);
        tracker.observe_text_at(
            resumed,
            started + Duration::from_millis(125),
            HudText::Scene(Situation::Waiting),
        );
        tracker.update_after_capture(resumed, None, Some(None), None, CaptureState::Fresh);
        assert_eq!(tracker.live_observation(resumed), None);
        assert_eq!(tracker.current_observation(resumed), None);

        let received = resumed + Duration::from_millis(250);
        tracker.observe_text_at(
            received,
            resumed + Duration::from_millis(125),
            HudText::Scene(Situation::Waiting),
        );
        tracker.update_after_capture(received, None, Some(None), None, CaptureState::Fresh);
        assert_eq!(
            tracker
                .live_observation(received)
                .unwrap()
                .detection
                .situation,
            Situation::Waiting,
        );
    }

    #[test]
    fn throttled_ticks_never_renew_capture_freshness() {
        let mut tracker = Tracker::default();
        let started = Instant::now();
        tracker.observe_text(started, HudText::Scene(Situation::Waiting));
        tracker.update_after_capture(started, None, Some(None), None, CaptureState::Fresh);
        for ms in (125..1_250).step_by(125) {
            let now = started + Duration::from_millis(ms);
            tracker.update_after_capture(now, None, None, None, CaptureState::Throttled);
            assert!(tracker.live_observation(now).is_some());
            assert_eq!(tracker.last_capture, Some(started));
        }
        let expired = started + MAX_CAPTURE_GAP;
        tracker.update_after_capture(expired, None, None, None, CaptureState::Throttled);
        assert_eq!(tracker.live_observation(expired), None);
    }

    #[test]
    fn four_second_queue_age_covers_slow_reads_without_renewing_old_text() {
        let mut tracker = Tracker::default();
        let started = Instant::now();
        for ms in (0..=6_000).step_by(125) {
            let now = started + Duration::from_millis(ms);
            if ms == 1_500 || ms == 3_500 {
                let captured = if ms == 1_500 {
                    started
                } else {
                    started + Duration::from_secs(2)
                };
                tracker.observe_text_at(now, captured, HudText::Scene(Situation::Waiting));
            }
            let fresh = ms % 250 == 0;
            tracker.update_after_capture(
                now,
                None,
                fresh.then_some(None),
                None,
                if fresh {
                    CaptureState::Fresh
                } else {
                    CaptureState::Throttled
                },
            );
            if (1_500..6_000).contains(&ms) {
                assert_eq!(
                    tracker.live_observation(now).unwrap().detection.situation,
                    Situation::Waiting,
                );
            } else {
                assert_eq!(tracker.live_observation(now), None);
            }
        }
    }
}
