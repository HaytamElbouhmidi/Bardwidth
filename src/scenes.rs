//! Bardwidth 0.10.0 | Situation recognition and stability.

use crate::{game_text::HudText, profile::Situation};
use std::time::{Duration, Instant};

const HOLD_CUE: Duration = Duration::from_millis(2_500);
const MAX_CAPTURE_GAP: Duration = Duration::from_millis(1_250);
const VISUAL_CONFIRMATION: Duration = Duration::from_millis(150);
const LOW_HEALTH_CONFIRMATION: Duration = Duration::from_millis(750);
const LOW_HEALTH_MAX_SAMPLE_GAP: Duration = Duration::from_millis(650);
const TEXT_CONFIRMATION: Duration = Duration::from_millis(500);
const TEXT_HOLD: Duration = Duration::from_secs(10);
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
            Self::Visual => "Custom visual cue",
            Self::Hud => "On-screen HUD cue",
            Self::Text => "On-screen text",
            Self::Fixed => "Fixed intensity for this game",
            Self::Held => "Holding the last confirmed cue",
            Self::Motion => "Motion estimate",
        }
    }

    pub fn confirmed(self) -> bool {
        !matches!(self, Self::Motion | Self::Fixed | Self::Held)
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Detection {
    pub situation: Situation,
    pub evidence: Evidence,
}

struct VisualCandidate {
    detection: Detection,
    since: Instant,
    last_sample: Instant,
}

#[derive(Default)]
pub struct Tracker {
    low_health: bool,
    last_capture: Option<Instant>,
    last_visual_decision: Option<Detection>,
    visual: Option<(Detection, Instant)>,
    visual_candidate: Option<VisualCandidate>,
    text: Option<(Situation, Instant)>,
    text_candidate: Option<(Situation, Instant)>,
    missed_text: bool,
    inactive_until: Option<Instant>,
    motion: Option<Situation>,
    motion_candidate: Option<(Situation, Instant)>,
}

impl Tracker {
    pub fn observe_text(&mut self, now: Instant, reading: HudText) {
        let situation = match reading {
            HudText::Inactive => {
                self.inactive_until = Some(now + TEXT_HOLD);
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
                if self.missed_text {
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
            self.text = Some((situation, now + TEXT_HOLD));
            self.text_candidate = None;
            return;
        }
        self.shorten_text_hold(now);
        let previous = self
            .text_candidate
            .filter(|(previous, _)| *previous == situation)
            .map(|(_, observed)| now.saturating_duration_since(observed));
        match previous {
            Some(age) if (TEXT_CONFIRMATION..=TEXT_CONFIRMATION_WINDOW).contains(&age) => {
                self.text = Some((situation, now + TEXT_HOLD));
                self.text_candidate = None;
            }
            Some(age) if age < TEXT_CONFIRMATION => {}
            _ => self.text_candidate = Some((situation, now)),
        }
    }

    pub fn inactive(&self, now: Instant) -> bool {
        self.capture_fresh(now) && self.inactive_until.is_some_and(|until| now < until)
    }

    fn capture_fresh(&self, now: Instant) -> bool {
        self.last_capture
            .is_some_and(|last| now.saturating_duration_since(last) < MAX_CAPTURE_GAP)
    }

    fn shorten_text_hold(&mut self, now: Instant) {
        if let Some((_, until)) = &mut self.text {
            *until = (*until).min(now + TEXT_CONTRADICTION_HOLD);
        }
    }

    fn clear_observations(&mut self) {
        self.last_visual_decision = None;
        self.visual = None;
        self.visual_candidate = None;
        self.text = None;
        self.text_candidate = None;
        self.missed_text = false;
        self.motion = None;
        self.motion_candidate = None;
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

    pub fn update(
        &mut self,
        now: Instant,
        health: Option<f32>,
        visual_sample: Option<Option<Detection>>,
        fallback: Option<Situation>,
    ) -> Option<Detection> {
        let captured = visual_sample.is_some() || fallback.is_some();
        if self.last_capture.is_some() && !self.capture_fresh(now) {
            self.inactive_until = None;
            self.last_capture = None;
            self.clear_observations();
        }
        if captured {
            self.last_capture = Some(now);
        }
        if self.inactive(now) {
            return None;
        }
        if let Some(sample) = visual_sample {
            self.observe_visual(now, sample);
        }
        self.observe_motion(now, fallback);
        let vision = self
            .visual
            .filter(|(_, until)| now < *until)
            .map(|(detection, _)| detection);
        let text = self
            .text
            .filter(|(_, until)| now < *until)
            .map(|(situation, _)| Detection {
                situation,
                evidence: Evidence::Text,
            });

        let health = health.filter(|value| (0.0..=1.0).contains(value));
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
                    Situation::Recovery
                },
                evidence: Evidence::Health,
            });
        }

        if !captured {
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
            });
        self.last_visual_decision = result.filter(|detection| detection.evidence.confirmed());
        result
    }
}

#[cfg(test)]
mod tests {
    use super::*;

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
            (0.0, Situation::Recovery),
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
    fn precise_hud_survives_generic_text_and_repeated_outcome_can_take_over() {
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

        for (ms, expected) in [(1_350, Situation::Boss), (2_100, Situation::Victory)] {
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
}
