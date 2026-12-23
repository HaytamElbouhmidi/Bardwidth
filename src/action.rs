//! Bardwidth v0.23.0 | How much is happening in any game, from its own sound and movement.
//!
//! Nothing here knows a particular game. Every signal is compared with what the same game usually
//! does, so a quiet puzzle and a loud shooter both get a calm end and a busy end of their own.
//!
//! The numbers below come from 20 recorded runs with known fights, conversations, menus and
//! results. Loudness over a second and a half tells a fight from a walk best. A picture that
//! hardly moves tells loud music from a fight.

use crate::profile::Situation;
use serde::{Deserialize, Serialize};
use std::time::{Duration, Instant};

/// Sound levels arrive this often. Pictures arrive about four times a second.
pub(crate) const SOUND_INTERVAL: Duration = Duration::from_millis(50);
const STEP: Duration = Duration::from_millis(250);
/// A signal older than this no longer describes the game.
const FRESH: Duration = Duration::from_millis(1_250);
/// Older behavior counts half after this many seconds, so new areas and volume changes are learned.
const HALF_LIFE: f32 = 300.0;
/// The game's own range replaces the starting guess over this many seconds.
const LEARNING: f32 = 45.0;
/// Part of the starting guess always stays. In a game that is one long fight, the fight would
/// otherwise become the new normal.
const MOST_TRUST: f32 = 0.9;
/// Loudness is averaged over this many sound levels, about a second and a half.
const HEARD: usize = 30;
/// Movement is averaged over the last second and a half. Whether the picture moves at all is
/// decided over three seconds, so a cut to another camera is not movement.
const SEEN: usize = 12;
const RECENT: usize = 6;
const SILENCE: f32 = -58.0;
/// A game that made no sound for this long is muted. Its silence then says nothing.
const MUTED: Duration = Duration::from_secs(20);

const RISE: Duration = Duration::from_millis(750);
/// Without sound a menu with a moving background or a scrolling map looks like a chase at first.
const RISE_UNHEARD: Duration = Duration::from_millis(2_600);
const FALL: Duration = Duration::from_millis(4_000);
/// Falling from action straight to a quiet moment needs a little more proof than one step down.
const SETTLE: Duration = Duration::from_millis(5_000);

/// The usual low and high end of one signal, kept for the next time the same game runs.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Span {
    pub low: f32,
    pub high: f32,
}

/// What Bardwidth has learned about one game. Two numbers for each signal.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Habits {
    pub loudness: Option<Span>,
    pub motion: Option<Span>,
}

impl Habits {
    pub fn valid(&self) -> bool {
        [self.loudness, self.motion]
            .into_iter()
            .flatten()
            .all(|span| {
                span.low.is_finite()
                    && span.high.is_finite()
                    && span.low < span.high
                    && span.low.abs() <= 200.0
                    && span.high.abs() <= 200.0
            })
    }
}

/// A fading record of how often each value of one signal occurs.
#[derive(Clone, Debug)]
struct Range {
    counts: Vec<f32>,
    from: f32,
    to: f32,
    /// Smaller differences than this are not a change of pace.
    narrowest: f32,
    start: Span,
    total: f32,
}

impl Range {
    fn new(from: f32, to: f32, bins: usize, narrowest: f32, start: Span) -> Self {
        Self {
            counts: vec![0.0; bins],
            from,
            to,
            narrowest,
            start,
            total: 0.0,
        }
    }

    fn add(&mut self, value: f32, seconds: f32) {
        let fade = 0.5_f32.powf(seconds / HALF_LIFE);
        self.counts.iter_mut().for_each(|count| *count *= fade);
        self.total = self.total * fade + seconds;
        let bins = self.counts.len();
        let place = (value - self.from) / (self.to - self.from) * bins as f32;
        self.counts[(place.max(0.0) as usize).min(bins - 1)] += seconds;
    }

    fn quantile(&self, share: f32) -> f32 {
        let wanted = self.total * share;
        let mut seen = 0.0;
        let width = (self.to - self.from) / self.counts.len() as f32;
        for (bin, count) in self.counts.iter().enumerate() {
            seen += count;
            if seen >= wanted && *count > 0.0 {
                return self.from + (bin as f32 + 0.5) * width;
            }
        }
        self.to
    }

    fn span(&self) -> Span {
        let trust = (self.total / LEARNING).min(1.0) * MOST_TRUST;
        if trust <= 0.0 {
            return self.start;
        }
        let blend = |own: f32, start: f32| own * trust + start * (1.0 - trust);
        let mut span = Span {
            low: blend(self.quantile(0.20), self.start.low),
            high: blend(self.quantile(0.85), self.start.high),
        };
        if span.high - span.low < self.narrowest {
            // A game that has only been quiet so far is quiet. One that has only been loud can
            // be a puzzle with loud music, so it stays in the middle until something changes.
            let middle = (span.high + span.low) * 0.5;
            let place = (middle - self.start.low) / (self.start.high - self.start.low);
            span.low = middle - self.narrowest * place.clamp(0.0, 0.5);
            span.high = span.low + self.narrowest;
        }
        span
    }

    /// 0 at the quiet end of this game, 1 at its busy end.
    fn place(&self, value: f32) -> f32 {
        let span = self.span();
        ((value - span.low) / (span.high - span.low)).clamp(0.0, 1.2)
    }

    fn learned(&self) -> Option<Span> {
        (self.total >= LEARNING).then(|| self.span())
    }
}

/// How much is going on. The number is the energy that fits it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
pub enum Pace {
    Quiet,
    #[default]
    Moving,
    Action,
}

impl Pace {
    pub fn label(self) -> &'static str {
        match self {
            Self::Quiet => "Quiet moment",
            Self::Moving => "On the move",
            Self::Action => "Lots of action",
        }
    }

    /// The closest situation that already has music rules in every game type.
    pub fn situation(self) -> Situation {
        match self {
            Self::Quiet => Situation::Exploration,
            Self::Moving => Situation::Traversal,
            Self::Action => Situation::Combat,
        }
    }

    pub fn of(situation: Situation) -> Option<Self> {
        match situation {
            Situation::Exploration => Some(Self::Quiet),
            Situation::Traversal => Some(Self::Moving),
            Situation::Combat => Some(Self::Action),
            _ => None,
        }
    }
}

/// The current estimate and which signals support it.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Reading {
    pub pace: Pace,
    /// 0 to 1 for the display.
    pub level: f32,
    pub hears: bool,
    pub sees: bool,
}

pub struct Sense {
    game: Option<String>,
    loudness: Range,
    motion: Range,
    last_sound: Option<Instant>,
    last_audible: Option<Instant>,
    /// Power of the last sound levels, in a ring.
    powers: [f32; HEARD],
    heard: usize,
    movements: [f32; SEEN],
    seen: usize,
    last_motion: Option<Instant>,
    last_step: Option<Instant>,
    level: Option<f32>,
    pace: Pace,
    waiting: Option<(Pace, Instant)>,
    /// Action needs signals that are strong right now, not only the echo of one loud moment.
    busy_since: Option<Instant>,
    /// This game was played before, so its usual range is known from the start.
    known: bool,
}

impl Default for Sense {
    fn default() -> Self {
        Self::with_habits(None, Habits::default())
    }
}

impl Sense {
    fn with_habits(game: Option<String>, habits: Habits) -> Self {
        let habits = if habits.valid() {
            habits
        } else {
            Habits::default()
        };
        Self {
            game,
            known: habits != Habits::default(),
            // Typical levels of a game at normal volume, used until its own range is known.
            loudness: Range::new(
                -80.0,
                0.0,
                80,
                16.0,
                habits.loudness.unwrap_or(Span {
                    low: -42.0,
                    high: -10.0,
                }),
            ),
            motion: Range::new(
                0.0,
                0.6,
                60,
                0.08,
                habits.motion.unwrap_or(Span {
                    low: 0.01,
                    high: 0.28,
                }),
            ),
            last_sound: None,
            last_audible: None,
            powers: [0.0; HEARD],
            heard: 0,
            movements: [0.0; SEEN],
            seen: 0,
            last_motion: None,
            last_step: None,
            level: None,
            pace: Pace::default(),
            waiting: None,
            busy_since: None,
        }
    }

    /// Start over for another game, with what is already known about it.
    pub fn follow(&mut self, game: Option<&str>, habits: Option<Habits>) -> bool {
        if self.game.as_deref() == game {
            return false;
        }
        *self = Self::with_habits(game.map(str::to_owned), habits.unwrap_or_default());
        true
    }

    pub fn game(&self) -> Option<&str> {
        self.game.as_deref()
    }

    /// What was learned, once the game ran long enough to mean something.
    pub fn habits(&self) -> Option<Habits> {
        let habits = Habits {
            loudness: self.loudness.learned(),
            motion: self.motion.learned(),
        };
        (habits != Habits::default()).then_some(habits)
    }

    /// The loudest sample of the game's own sound since the last call, from 0 to 1.
    pub fn hear(&mut self, at: Instant, peak: f32) {
        if !peak.is_finite() || self.last_sound.is_some_and(|last| at <= last) {
            return;
        }
        if self
            .last_sound
            .is_none_or(|last| at.saturating_duration_since(last) > FRESH)
        {
            // Sound that starts again after a pause says nothing about the time before it.
            self.heard = 0;
        }
        let level = peak.clamp(0.0, 1.0) + 1e-4;
        self.powers[self.heard % HEARD] = level * level;
        self.heard += 1;
        self.last_sound = Some(at);
        if self.loud() > SILENCE {
            self.last_audible = Some(at);
        }
    }

    /// Average loudness of the last second and a half in decibels.
    fn loud(&self) -> f32 {
        let count = self.heard.min(HEARD);
        if count == 0 {
            return -80.0;
        }
        10.0 * (self.powers[..count].iter().sum::<f32>() / count as f32).log10()
    }

    /// The share of the picture that changed since the last one, from 0 to 1.
    pub fn see(&mut self, at: Instant, motion: f32) {
        if !motion.is_finite() || self.last_motion.is_some_and(|last| at <= last) {
            return;
        }
        if self
            .last_motion
            .is_none_or(|last| at.saturating_duration_since(last) > FRESH)
        {
            self.seen = 0;
        }
        self.movements[self.seen % SEEN] = motion.clamp(0.0, 1.0);
        self.seen += 1;
        self.last_motion = Some(at);
    }

    /// Movement of the last second and a half, and whether the picture moves at all, from 0 for a
    /// still picture to 1.
    fn movement(&self) -> (f32, f32) {
        let count = self.seen.min(SEEN);
        let recent = self.seen.min(RECENT);
        let mean = (1..=recent)
            .map(|back| self.movements[(self.seen - back) % SEEN])
            .sum::<f32>()
            / recent.max(1) as f32;
        let mut sorted = self.movements;
        sorted[..count].sort_by(f32::total_cmp);
        let usual = sorted[count / 2];
        (mean, ((usual - 0.008) / 0.052).clamp(0.0, 1.0))
    }

    fn hears(&self, now: Instant) -> bool {
        self.last_sound
            .is_some_and(|last| now.saturating_duration_since(last) < FRESH)
    }

    fn sees(&self, now: Instant) -> bool {
        self.seen > 0
            && self
                .last_motion
                .is_some_and(|last| now.saturating_duration_since(last) < FRESH)
    }

    /// Combine the fresh signals. Returns nothing while the game can be neither heard nor seen.
    pub fn update(&mut self, now: Instant) -> Option<Reading> {
        let sees = self.sees(now);
        let muted = self
            .last_audible
            .is_none_or(|last| now.saturating_duration_since(last) >= MUTED);
        let hears = self.hears(now) && (sees || !muted);
        if !hears && !sees {
            self.level = None;
            self.waiting = None;
            self.busy_since = None;
            self.last_step = None;
            return None;
        }
        let elapsed = self
            .last_step
            .map_or(STEP, |last| now.saturating_duration_since(last));
        if elapsed >= STEP {
            self.last_step = Some(now);
            let steps = (elapsed.as_secs_f32() / STEP.as_secs_f32()).clamp(1.0, 4.0);
            self.step(now, hears, sees, steps);
        }
        Some(Reading {
            pace: self.pace,
            level: self.level.unwrap_or(0.5).clamp(0.0, 1.0),
            hears: hears && self.loud() > SILENCE,
            sees,
        })
    }

    fn step(&mut self, now: Instant, hears: bool, sees: bool, steps: f32) {
        let seconds = STEP.as_secs_f32() * steps;
        let loud = self.loud();
        let audible = hears && loud > SILENCE;
        let sound = audible.then(|| {
            self.loudness.add(loud, seconds);
            self.loudness.place(loud)
        });
        let picture = sees.then(|| {
            let (mean, moves) = self.movement();
            self.motion.add(mean, seconds);
            (self.motion.place(mean), moves)
        });
        let now_level = match (sound, picture) {
            // Loud music over a picture that stands still is a menu, a puzzle or a conversation.
            (Some(sound), Some((motion, moves))) => {
                (0.8 * sound + 0.1 * motion).min(0.5 + moves)
            }
            (Some(sound), None) => 0.8 * sound + 0.05,
            // A silent game relies on its picture.
            (None, Some((motion, _))) => motion,
            (None, None) => 0.0,
        };
        let previous = self.level.unwrap_or(now_level);
        let weight = if now_level > previous { 0.40 } else { 0.30 };
        let level = previous + (1.0 - (1.0_f32 - weight).powf(steps)) * (now_level - previous);
        self.level = Some(level);

        self.busy_since = if now_level > 0.45 {
            self.busy_since.or(Some(now))
        } else {
            None
        };

        // A new game mostly starts with a menu and loud music. Until its range is known, only a
        // clear case counts as action.
        let learning = !self.known && self.loudness.total.max(self.motion.total) < LEARNING;
        let busy = if learning { 0.78 } else { 0.66 };
        let wanted = match self.pace {
            Pace::Action if level > 0.50 => Pace::Action,
            Pace::Quiet if level < 0.50 => Pace::Quiet,
            _ if level > busy => Pace::Action,
            _ if level < 0.30 => Pace::Quiet,
            _ => Pace::Moving,
        };
        if wanted == self.pace {
            self.waiting = None;
            return;
        }
        let since = match self.waiting {
            // Moving further in the same direction keeps the time already waited.
            Some((pending, since)) if (pending > self.pace) == (wanted > self.pace) => since,
            _ => now,
        };
        self.waiting = Some((wanted, since));
        let needed = if wanted > self.pace {
            if audible {
                RISE
            } else {
                RISE_UNHEARD
            }
        } else if self.pace == Pace::Action && wanted == Pace::Quiet {
            SETTLE
        } else {
            FALL
        };
        let since = if wanted == Pace::Action {
            self.busy_since
        } else {
            Some(since)
        };
        if since.is_some_and(|since| now.saturating_duration_since(since) >= needed) {
            self.pace = wanted;
            self.waiting = None;
        }
    }
}

/// A recorded game as the production code reads it, for the interface tour.
#[cfg(all(test, target_os = "linux"))]
pub(crate) fn recorded(rows: &str) -> Vec<(f32, Reading)> {
    tests::readings(rows)
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Game {
        sense: Sense,
        now: Instant,
        tick: u64,
    }

    impl Game {
        fn new(habits: Option<Habits>) -> Self {
            let mut sense = Sense::default();
            sense.follow(Some("anything.exe"), habits);
            Self {
                sense,
                now: Instant::now(),
                tick: 0,
            }
        }

        /// Play one part of a game and return the time until its pace was `wanted`, if it was.
        fn play(
            &mut self,
            seconds: f32,
            volume: f32,
            shots: f32,
            motion: Option<f32>,
            wanted: Pace,
        ) -> Option<f32> {
            let mut reached = None;
            for step in 0..(seconds * 20.0) as u64 {
                self.now += SOUND_INTERVAL;
                self.tick += 1;
                let since = (step as f32 / 20.0) % (1.0 / shots.max(0.01));
                let bang = if shots > 0.0 {
                    (-since * 9.0).exp()
                } else {
                    0.0
                };
                let murmur = 0.10 + 0.02 * (self.tick as f32 * 0.7).sin();
                if volume > 0.0 {
                    self.sense
                        .hear(self.now, volume * (murmur + 0.9 * bang).min(1.0));
                }
                if let Some(motion) = motion.filter(|_| self.tick.is_multiple_of(5)) {
                    self.sense.see(self.now, motion);
                }
                let reading = self.sense.update(self.now);
                if reading.is_some_and(|reading| reading.pace == wanted) {
                    reached.get_or_insert(step as f32 / 20.0);
                } else {
                    reached = None;
                }
            }
            reached
        }
    }

    #[test]
    fn a_fight_is_noticed_within_two_seconds_in_loud_and_quiet_games() {
        for volume in [0.9, 0.12, 0.02] {
            let mut game = Game::new(None);
            game.play(90.0, volume, 0.15, Some(0.05), Pace::Quiet);
            game.play(20.0, volume, 5.0, Some(0.30), Pace::Action);
            game.play(60.0, volume, 0.15, Some(0.05), Pace::Quiet);
            let rise = game.play(15.0, volume, 5.0, Some(0.30), Pace::Action);
            assert!(rise.is_some_and(|time| time <= 2.0), "{volume}: {rise:?}");
            let fall = game.play(30.0, volume, 0.15, Some(0.05), Pace::Quiet);
            assert!(
                fall.is_some_and(|time| (4.0..=14.0).contains(&time)),
                "{volume}: {fall:?}"
            );
        }
    }

    #[test]
    fn sound_alone_is_enough_when_the_picture_cannot_be_read() {
        let mut game = Game::new(None);
        game.play(80.0, 0.5, 0.1, None, Pace::Quiet);
        let rise = game.play(15.0, 0.5, 6.0, None, Pace::Action);
        assert!(rise.is_some_and(|time| time <= 2.5), "{rise:?}");
        let reading = game.sense.update(game.now).unwrap();
        assert!(reading.hears && !reading.sees);
    }

    #[test]
    fn a_silent_pause_in_a_game_that_can_only_be_heard_is_quiet() {
        let mut game = Game::new(None);
        game.play(40.0, 0.5, 5.0, None, Pace::Action);
        assert_eq!(game.sense.pace, Pace::Action);
        for _ in 0..200 {
            game.now += SOUND_INTERVAL;
            game.sense.hear(game.now, 0.0);
            assert!(game.sense.update(game.now).is_some());
        }
        assert_eq!(game.sense.pace, Pace::Quiet);
    }

    #[test]
    fn a_muted_game_still_follows_its_picture() {
        let mut game = Game::new(None);
        game.play(70.0, 0.0, 0.0, Some(0.02), Pace::Quiet);
        let rise = game.play(15.0, 0.0, 0.0, Some(0.35), Pace::Action);
        assert!(rise.is_some_and(|time| time <= 4.0), "{rise:?}");
        assert!(!game.sense.update(game.now).unwrap().hears);
        // Muted and without a picture there is nothing left to go by.
        for step in 0..60 {
            game.sense.hear(game.now + SOUND_INTERVAL * step, 0.0);
        }
        assert_eq!(game.sense.update(game.now + SOUND_INTERVAL * 60), None);
    }

    #[test]
    fn one_bang_or_a_short_lull_does_not_change_the_pace() {
        let mut game = Game::new(None);
        game.play(90.0, 0.5, 0.1, Some(0.04), Pace::Quiet);
        game.play(0.4, 0.9, 6.0, Some(0.30), Pace::Quiet);
        assert_ne!(game.sense.pace, Pace::Action);
        game.play(5.0, 0.5, 0.1, Some(0.04), Pace::Quiet);
        assert_ne!(game.sense.pace, Pace::Action, "one bang is not a fight");
        game.play(20.0, 0.5, 6.0, Some(0.30), Pace::Action);
        assert_eq!(game.sense.pace, Pace::Action);
        game.play(2.5, 0.5, 0.1, Some(0.04), Pace::Action);
        assert_eq!(
            game.sense.pace,
            Pace::Action,
            "a short lull keeps the fight going"
        );
    }

    #[test]
    fn loud_music_in_the_menu_of_a_new_game_is_not_action_yet() {
        let mut game = Game::new(None);
        game.play(40.0, 0.35, 2.0, Some(0.10), Pace::Moving);
        assert_eq!(game.sense.pace, Pace::Moving, "{:?}", game.sense.level);
    }

    #[test]
    fn an_even_game_stays_in_the_middle() {
        let mut game = Game::new(None);
        game.play(200.0, 0.4, 2.0, Some(0.08), Pace::Moving);
        let mut changes = 0;
        let mut last = game.sense.pace;
        for _ in 0..60 {
            game.play(2.0, 0.42, 2.0, Some(0.085), Pace::Moving);
            changes += usize::from(game.sense.pace != last);
            last = game.sense.pace;
        }
        assert!(
            changes <= 1,
            "{changes} changes in a game that does not vary"
        );
        assert_ne!(last, Pace::Quiet);
    }

    #[test]
    fn a_game_that_was_only_quiet_so_far_is_quiet_and_not_in_the_middle() {
        let mut game = Game::new(None);
        game.play(120.0, 0.05, 0.05, Some(0.01), Pace::Quiet);
        assert_eq!(game.sense.pace, Pace::Quiet);
        // Loud music from start to end is not a fight.
        let mut game = Game::new(None);
        game.play(120.0, 5.0, 0.0, Some(0.06), Pace::Moving);
        assert_ne!(game.sense.pace, Pace::Action);
    }

    #[test]
    fn a_game_is_remembered_and_another_game_starts_fresh() {
        let mut game = Game::new(None);
        assert_eq!(game.sense.habits(), None, "nothing is known yet");
        for _ in 0..4 {
            game.play(30.0, 0.05, 0.1, Some(0.02), Pace::Quiet);
            game.play(15.0, 0.05, 6.0, Some(0.10), Pace::Action);
        }
        let habits = game.sense.habits().unwrap();
        assert!(habits.valid(), "{habits:?}");
        let mut again = Game::new(Some(habits));
        again.play(8.0, 0.05, 0.1, Some(0.02), Pace::Quiet);
        let rise = again.play(8.0, 0.05, 6.0, Some(0.10), Pace::Action);
        assert!(rise.is_some_and(|time| time <= 2.5), "{rise:?} {habits:?}");
        assert!(!again.sense.follow(Some("anything.exe"), None));
        assert!(again.sense.follow(Some("other.exe"), None));
        assert_eq!(again.sense.habits(), None);
        let broken = Habits {
            loudness: Some(Span {
                low: 3.0,
                high: f32::NAN,
            }),
            ..Habits::default()
        };
        assert!(!broken.valid());
    }

    /// Two rows of numbers from a real game: loudness every 50 ms and movement every 250 ms.
    fn replay(rows: &str, habits: Option<Habits>, mut seen: impl FnMut(f32, Reading)) -> Sense {
        let mut lines = rows.lines().map(|line| {
            (0..line.len() / 2)
                .map(|at| f32::from(u8::from_str_radix(&line[at * 2..at * 2 + 2], 16).unwrap()))
                .collect::<Vec<_>>()
        });
        let (sound, motion) = (lines.next().unwrap(), lines.next().unwrap());
        let mut sense = Sense::default();
        sense.follow(Some("game.exe"), habits);
        let start = Instant::now();
        for (tick, level) in sound.into_iter().enumerate() {
            let now = start + SOUND_INTERVAL * tick as u32;
            sense.hear(now, 10_f32.powf((level / 2.0 - 80.0) / 20.0));
            if tick % 5 == 0 {
                sense.see(now, motion[tick / 5] / 250.0);
                if let Some(reading) = sense.update(now) {
                    seen(tick as f32 / 20.0, reading);
                }
            }
        }
        sense
    }

    /// How much of a stretch of a recorded game was read as each pace.
    fn shares(rows: &str, from: f32, to: f32) -> [f32; 3] {
        let mut counts = [0.0; 3];
        replay(rows, None, |time, reading| {
            if (from..to).contains(&time) {
                counts[reading.pace as usize] += 1.0;
            }
        });
        let total: f32 = counts.iter().sum();
        counts.map(|count| count / total)
    }

    /// Numbers from free games that I played and watched. tests/action describes each one.
    #[test]
    fn recorded_games_are_read_the_way_they_were_played() {
        const QUIET: usize = 0;
        const ACTION: usize = 2;
        let doom = include_str!("../tests/action/shooter-doom.txt");
        let arena = include_str!("../tests/action/shooter-arena.txt");
        let puzzle = include_str!("../tests/action/puzzle.txt");
        let adventure = include_str!("../tests/action/adventure.txt");
        let race = include_str!("../tests/action/ski-race.txt");
        let space = include_str!("../tests/action/space-shooter.txt");
        let platformer = include_str!("../tests/action/platformer.txt");
        // Fights, a walk through empty corridors, then the next fight.
        assert!(shares(doom, 15.0, 60.0)[ACTION] > 0.9);
        assert!(shares(doom, 112.0, 117.0)[ACTION] == 0.0);
        assert!(shares(doom, 134.0, 147.0)[ACTION] > 0.9);
        // Five players fight without a break.
        assert!(shares(arena, 20.0, 165.0)[ACTION] > 0.95);
        // Nothing in a slow puzzle is a fight.
        assert!(shares(puzzle, 0.0, 138.0)[ACTION] == 0.0);
        // A conversation, then an escape with an explosion.
        assert!(shares(adventure, 18.0, 70.0)[ACTION] == 0.0);
        assert!(shares(adventure, 85.0, 105.0)[ACTION] > 0.7);
        // A downhill race, then the results with the penguin standing still.
        assert!(shares(race, 20.0, 80.0)[ACTION] > 0.95);
        assert!(shares(race, 95.0, 120.0)[QUIET] > 0.95);
        // The game is over after half a minute and only the text blinks.
        assert!(shares(space, 60.0, 110.0)[QUIET] > 0.95);
        // Running and jumping is never a quiet moment.
        assert!(shares(platformer, 5.0, 148.0)[QUIET] == 0.0);
    }

    #[cfg(target_os = "linux")]
    pub(crate) fn readings(rows: &str) -> Vec<(f32, Reading)> {
        let mut result = Vec::new();
        replay(rows, None, |time, reading| result.push((time, reading)));
        result
    }

    /// Show how recorded games are read. One character is one second.
    #[test]
    #[ignore = "Needs BARDWIDTH_ACTION_DIR with recorded numbers"]
    fn show_recorded_games() {
        let folder = std::env::var_os("BARDWIDTH_ACTION_DIR").unwrap();
        let mut files: Vec<_> = std::fs::read_dir(folder)
            .unwrap()
            .map(|entry| entry.unwrap().path())
            .collect();
        files.sort();
        for file in files {
            let rows = std::fs::read_to_string(&file).unwrap();
            let (mut level, mut pace) = (String::new(), String::new());
            let sense = replay(&rows, None, |time, reading| {
                if time.fract() == 0.0 {
                    level.push(b" .:-=+*#%@"[(reading.level * 9.0) as usize] as char);
                    pace.push(match reading.pace {
                        Pace::Quiet => ' ',
                        Pace::Moving => '-',
                        Pace::Action => '#',
                    });
                }
            });
            let name = file.file_stem().unwrap().to_string_lossy();
            println!("{name:<12}{level}\n{:<12}{pace}\n{:?}", "", sense.habits());
        }
    }

    #[test]
    fn missing_signals_end_the_estimate() {
        let mut game = Game::new(None);
        game.play(10.0, 0.5, 1.0, Some(0.1), Pace::Moving);
        assert!(
            game.sense
                .update(game.now + Duration::from_millis(500))
                .is_some()
        );
        assert!(
            game.sense
                .update(game.now + Duration::from_secs(2))
                .is_none()
        );
        game.sense.hear(game.now, f32::NAN);
        assert!(
            game.sense
                .update(game.now + Duration::from_secs(2))
                .is_none()
        );
    }
}
