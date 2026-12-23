//! Bardwidth v0.24.0 | Shapes on the screen count as a fight only when the game agrees.

use crate::{
    action::{Pace, Reading},
    adaptive_music::is_pressure,
    profile::Situation,
};
use std::time::{Duration, Instant};

/// A boss keeps its health bar for a while. A passing shape does not.
const BOSS_PICTURES: u8 = 4;
/// A picture that stands still without a sound for this long is not a fight, whatever it shows.
const STILL_SCREEN: Duration = Duration::from_secs(10);

#[derive(Default)]
pub(super) struct Shapes {
    boss_pictures: u8,
    still_since: Option<Instant>,
}

impl Shapes {
    pub(super) fn reset(&mut self) {
        *self = Self::default();
    }

    /// Follow how much is going on, with or without a new picture.
    pub(super) fn feel(&mut self, action: Option<Reading>, now: Instant) {
        let still = action.is_some_and(|action| action.pace == Pace::Quiet && action.level < 0.1);
        self.still_since = still.then(|| self.still_since.unwrap_or(now));
    }

    /// What a shape in a new picture stands for. `current` is the moment that was read last.
    pub(super) fn judge(
        &mut self,
        shape: Option<Situation>,
        combat: bool,
        current: Option<Situation>,
        action: Option<Reading>,
        now: Instant,
    ) -> Option<Situation> {
        self.boss_pictures = if shape == Some(Situation::Boss) {
            self.boss_pictures.saturating_add(1)
        } else {
            0
        };
        // A red bar in a menu can look like the health of a boss. A fight is also loud or fast.
        let calm = current.is_none_or(|scene| !is_pressure(scene))
            && action.is_some_and(|action| action.pace != Pace::Action && action.level < 0.5);
        let still = self
            .still_since
            .is_some_and(|since| now.saturating_duration_since(since) >= STILL_SCREEN);
        shape
            .filter(|scene| *scene != Situation::Boss || self.boss_pictures >= BOSS_PICTURES)
            .or_else(|| combat.then_some(Situation::Combat))
            .filter(|scene| !(calm || still) || !is_pressure(*scene))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn reading(pace: Pace, level: f32) -> Option<Reading> {
        Some(Reading {
            pace,
            level,
            hears: true,
            sees: true,
        })
    }

    const BOSS: Option<Situation> = Some(Situation::Boss);

    /// Four pictures each second, like the app.
    fn watch(
        shapes: &mut Shapes,
        now: &mut Instant,
        seconds: u32,
        current: Option<Situation>,
        action: Option<Reading>,
    ) -> Option<Situation> {
        let mut last = None;
        for _ in 0..seconds * 4 {
            *now += Duration::from_millis(250);
            shapes.feel(action, *now);
            last = shapes.judge(BOSS, false, current, action, *now);
        }
        last
    }

    #[test]
    fn a_boss_bar_has_to_stay_and_needs_a_fight() {
        let now = Instant::now();
        let mut shapes = Shapes::default();
        let fight = reading(Pace::Action, 0.9);
        let mut judge = |shape, action| shapes.judge(shape, false, None, action, now);
        assert_eq!(judge(BOSS, fight), None);
        assert_eq!(judge(BOSS, fight), None);
        assert_eq!(judge(None, fight), None);
        for _ in 0..3 {
            assert_eq!(judge(BOSS, fight), None);
        }
        assert_eq!(judge(BOSS, fight), BOSS);
        assert_eq!(judge(BOSS, reading(Pace::Quiet, 0.2)), None);
        // Without sound and movement to compare with, the bar is all there is.
        assert_eq!(judge(BOSS, None), BOSS);
        assert_eq!(
            judge(Some(Situation::LowHealth), fight),
            Some(Situation::LowHealth)
        );
    }

    #[test]
    fn a_slow_boss_fight_goes_on_but_a_screen_that_stands_still_ends_it() {
        let mut now = Instant::now();
        let mut shapes = Shapes::default();
        let fight = reading(Pace::Action, 0.8);
        assert_eq!(watch(&mut shapes, &mut now, 3, None, fight), BOSS);
        // The boss waits, but the game still has sound.
        let slow = reading(Pace::Quiet, 0.2);
        assert_eq!(watch(&mut shapes, &mut now, 60, BOSS, slow), BOSS);
        // The last screen of a game with a colored bar, or a long break.
        let silent = reading(Pace::Quiet, 0.0);
        assert_eq!(watch(&mut shapes, &mut now, 9, BOSS, silent), BOSS);
        assert_eq!(watch(&mut shapes, &mut now, 3, BOSS, silent), None);
        assert_eq!(
            watch(
                &mut shapes,
                &mut now,
                60,
                Some(Situation::Exploration),
                silent
            ),
            None
        );
        // The fight goes on after the break.
        assert_eq!(
            watch(
                &mut shapes,
                &mut now,
                2,
                Some(Situation::Exploration),
                fight
            ),
            BOSS
        );
    }
}
