//! Bardwidth 0.5.0 | Situation recognition and stability.

use crate::profile::Situation;
use std::time::{Duration, Instant};

const HOLD_CUE: Duration = Duration::from_millis(2500);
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
            Self::Motion => "Motion estimate",
        }
    }

    pub fn confirmed(self) -> bool {
        !matches!(self, Self::Motion | Self::Fixed)
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Detection {
    pub situation: Situation,
    pub evidence: Evidence,
}

#[derive(Default)]
pub struct Tracker {
    low_health: bool,
    visual: Option<(Detection, Instant)>,
    candidate: Option<Detection>,
    text: Option<(Situation, Instant)>,
}

impl Tracker {
    pub fn observe_text(&mut self, now: Instant, label: Option<Situation>) {
        if let Some(situation) = label {
            self.text = Some((situation, now + Duration::from_secs(8)));
        }
    }

    pub fn update(
        &mut self,
        now: Instant,
        health: Option<f32>,
        visual_sample: Option<Option<Detection>>,
        fallback: Option<Situation>,
    ) -> Option<Detection> {
        if let Some(sample) = visual_sample {
            // Let two fresh frames confirm a new cue. Keep it through short occlusions.
            if let Some(detection) = sample
                && self.candidate == sample
            {
                self.visual = Some((detection, now + HOLD_CUE));
            }
            self.candidate = sample;
        }
        if self.visual.is_some_and(|(_, until)| now >= until) {
            self.visual = None;
            self.candidate = None;
        }
        if self.text.is_some_and(|(_, until)| now >= until) {
            self.text = None;
        }
        if let Some((situation @ (Situation::Victory | Situation::Recovery), _)) = self.text {
            return Some(Detection {
                situation,
                evidence: Evidence::Text,
            });
        }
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
        if health == Some(0.0) {
            return Some(Detection {
                situation: Situation::Recovery,
                evidence: Evidence::Health,
            });
        }
        if self.low_health {
            return Some(Detection {
                situation: Situation::LowHealth,
                evidence: Evidence::Health,
            });
        }
        if let Some((detection, _)) = self.visual
            && detection.evidence == Evidence::Visual
        {
            return Some(detection);
        }
        if let Some((situation, _)) = self.text {
            return Some(Detection {
                situation,
                evidence: Evidence::Text,
            });
        }
        if let Some((detection, _)) = self.visual {
            return Some(detection);
        }
        fallback.map(|situation| Detection {
            situation,
            evidence: Evidence::Motion,
        })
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
}
