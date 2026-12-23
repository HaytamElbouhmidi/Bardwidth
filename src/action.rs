//! Bardwidth v0.23.0 | How much is happening in any game, from its own sound and movement.
//!
//! Nothing here knows a particular game. Loudness is compared with the last minute or two of the
//! same game, so a quiet puzzle and a loud shooter both get a calm end and a busy end.
//!
//! The numbers below come from 21 recorded runs with known fights, conversations, menus and
//! results. I also tried them at lower volumes, under other soundtracks and in long sessions.

use crate::profile::Situation;
use std::time::{Duration, Instant};

/// Sound levels arrive this often. Pictures arrive about four times a second.
pub(crate) const SOUND_INTERVAL: Duration = Duration::from_millis(50);
const STEP: Duration = Duration::from_millis(250);
/// A signal older than this no longer describes the game.
const FRESH: Duration = Duration::from_millis(1_250);
/// Older behavior counts half after this many seconds. A new area, or a game that was turned
/// down, is learned in about a minute.
const HALF_LIFE: f32 = 45.0;
/// The game's own range replaces the starting guess over this many seconds. Until then nothing
/// counts as action, because most games start with loud music.
const LEARNING: f32 = 6.0;
/// Where the quiet and the busy end lie in the record. The rarest moments do not count.
const QUIET_END: f32 = 0.10;
const BUSY_END: f32 = 0.95;
/// Loudness of the last half second. Its loudest moment is left out, so one bang stays one bang.
const HEARD: usize = 10;
/// Whether the picture moves is decided over four seconds. A cut to another camera is not movement.
const SEEN: usize = 16;
const SILENCE: f32 = -58.0;
/// A game that made no sound for this long is muted. Its silence then says nothing.
const MUTED: Duration = Duration::from_secs(20);

/// Below the first level a game is quiet. Above the second one it is full of action.
const QUIET_LEVEL: f32 = 0.26;
const BUSY_LEVEL: f32 = 0.62;

const RISE: Duration = Duration::from_millis(1_000);
/// Without sound a menu with a moving background or a scrolling map looks like a chase at first.
const RISE_UNHEARD: Duration = Duration::from_millis(2_600);
const FALL: Duration = Duration::from_millis(5_000);

#[derive(Clone, Copy, Debug, PartialEq)]
struct Span {
    low: f32,
    high: f32,
}

/// Where a signal belongs that hardly changes. Up to `low` it is as good as nothing. From `high`
/// on it can be a soundtrack or an engine, so it stays at `place`, below the middle.
#[derive(Clone, Copy, Debug)]
struct Steady {
    low: f32,
    high: f32,
    place: f32,
}

/// A fading record of how often each value of one signal occurs.
#[derive(Clone, Debug)]
struct Range {
    counts: Vec<f32>,
    from: f32,
    to: f32,
    /// Smaller differences than this are not a change of pace. Music in a game swells too.
    narrowest: f32,
    steady: Steady,
    start: Span,
    total: f32,
}

impl Range {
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
        let trust = (self.total / LEARNING).min(1.0);
        if trust <= 0.0 {
            return self.start;
        }
        let mut own = Span {
            low: self.quantile(QUIET_END),
            high: self.quantile(BUSY_END),
        };
        if own.high - own.low < self.narrowest {
            let Steady { low, high, place } = self.steady;
            let middle = (own.high + own.low) * 0.5;
            let place = place * ((middle - low) / (high - low)).clamp(0.0, 1.0);
            own.low = middle - self.narrowest * place;
            own.high = own.low + self.narrowest;
        }
        let blend = |own: f32, start: f32| own * trust + start * (1.0 - trust);
        Span {
            low: blend(own.low, self.start.low),
            high: blend(own.high, self.start.high),
        }
    }

    /// 0 at the quiet end of this game, 1 at its busy end.
    fn place(&self, value: f32) -> f32 {
        let span = self.span();
        ((value - span.low) / (span.high - span.low)).clamp(0.0, 1.2)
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

impl Reading {
    /// Where a mark belongs on a scale with one third for each pace. It stays in the part of the
    /// current pace and waits at its edge until a change is certain.
    pub fn position(&self) -> f32 {
        let place = if self.level < QUIET_LEVEL {
            self.level / QUIET_LEVEL
        } else if self.level < BUSY_LEVEL {
            1.0 + (self.level - QUIET_LEVEL) / (BUSY_LEVEL - QUIET_LEVEL)
        } else {
            2.0 + (self.level - BUSY_LEVEL) / (1.0 - BUSY_LEVEL)
        };
        let part = self.pace as u8 as f32;
        place.clamp(part + 0.06, part + 0.94) / 3.0
    }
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
}

impl Default for Sense {
    fn default() -> Self {
        Self {
            game: None,
            // Decibels. The start is a game at normal volume, until its own range is known.
            loudness: Range {
                counts: vec![0.0; 160],
                from: -80.0,
                to: 0.0,
                narrowest: 8.0,
                steady: Steady {
                    low: -52.0,
                    high: -42.0,
                    place: 0.40,
                },
                start: Span {
                    low: -32.0,
                    high: -10.0,
                },
                total: 0.0,
            },
            // The share of the picture that changed.
            motion: Range {
                counts: vec![0.0; 60],
                from: 0.0,
                to: 0.6,
                narrowest: 0.12,
                steady: Steady {
                    low: 0.02,
                    high: 0.10,
                    place: 0.5,
                },
                start: Span {
                    low: 0.02,
                    high: 0.18,
                },
                total: 0.0,
            },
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
}

impl Sense {
    /// Start over for another game.
    pub fn follow(&mut self, game: &str) -> bool {
        if self.game.as_deref() == Some(game) {
            return false;
        }
        *self = Self {
            game: Some(game.to_owned()),
            ..Self::default()
        };
        true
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

    /// Loudness of the last half second in decibels, without its loudest moment.
    fn loud(&self) -> f32 {
        let count = self.heard.min(HEARD);
        if count == 0 {
            return -80.0;
        }
        let powers = &self.powers[..count];
        let mut total: f32 = powers.iter().sum();
        let mut left = count;
        if count == HEARD {
            total -= powers.iter().copied().fold(0.0, f32::max);
            left -= 1;
        }
        10.0 * (total.max(1e-8) / left as f32).log10()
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

    /// Movement of the last second and a half, and how clearly the picture moves at all, from 0
    /// for a still picture to 1.
    fn movement(&self) -> (f32, f32) {
        let count = self.seen.min(SEEN);
        let recent = self.seen.min(6);
        let mean = (1..=recent)
            .map(|back| self.movements[(self.seen - back) % SEEN])
            .sum::<f32>()
            / recent.max(1) as f32;
        let mut sorted = self.movements;
        sorted[..count].sort_by(f32::total_cmp);
        (mean, ((sorted[count / 2] - 0.012) / 0.048).clamp(0.0, 1.0))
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
            (Some(sound), Some((_, moves))) => (0.9 * sound).min(0.20 + 0.55 * moves),
            (Some(sound), None) => 0.9 * sound,
            // A silent game relies on its picture.
            (None, Some((motion, _))) => motion,
            (None, None) => 0.0,
        };
        let previous = self.level.unwrap_or(now_level);
        let left = if now_level > previous { 0.8_f32 } else { 0.7 };
        let level = previous + (1.0 - left.powf(steps)) * (now_level - previous);
        self.level = Some(level);

        self.busy_since = if now_level > 0.45 {
            self.busy_since.or(Some(now))
        } else {
            None
        };

        let starting = self.loudness.total.max(self.motion.total) < LEARNING;
        let wanted = match self.pace {
            Pace::Action if level > 0.45 => Pace::Action,
            Pace::Quiet if level < 0.55 => Pace::Quiet,
            _ if level > BUSY_LEVEL && !starting => Pace::Action,
            _ if level < QUIET_LEVEL => Pace::Quiet,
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
            if audible { RISE } else { RISE_UNHEARD }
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
        fn new() -> Self {
            let mut sense = Sense::default();
            sense.follow("anything.exe");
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
    fn a_fight_is_noticed_within_seconds_in_loud_and_quiet_games() {
        for volume in [0.9, 0.12, 0.02] {
            let mut game = Game::new();
            game.play(90.0, volume, 0.15, Some(0.05), Pace::Quiet);
            game.play(20.0, volume, 5.0, Some(0.30), Pace::Action);
            game.play(60.0, volume, 0.15, Some(0.05), Pace::Quiet);
            let rise = game.play(15.0, volume, 5.0, Some(0.30), Pace::Action);
            assert!(rise.is_some_and(|time| time <= 2.5), "{volume}: {rise:?}");
            let fall = game.play(30.0, volume, 0.15, Some(0.05), Pace::Quiet);
            assert!(
                fall.is_some_and(|time| (4.0..=14.0).contains(&time)),
                "{volume}: {fall:?}"
            );
        }
    }

    #[test]
    fn sound_alone_is_enough_when_the_picture_cannot_be_read() {
        let mut game = Game::new();
        game.play(80.0, 0.5, 0.1, None, Pace::Quiet);
        let rise = game.play(15.0, 0.5, 6.0, None, Pace::Action);
        assert!(rise.is_some_and(|time| time <= 2.5), "{rise:?}");
        let reading = game.sense.update(game.now).unwrap();
        assert!(reading.hears && !reading.sees);
    }

    #[test]
    fn a_silent_pause_in_a_game_that_can_only_be_heard_is_quiet() {
        let mut game = Game::new();
        game.play(40.0, 0.5, 0.1, None, Pace::Quiet);
        game.play(20.0, 0.5, 5.0, None, Pace::Action);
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
        let mut game = Game::new();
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
        let mut game = Game::new();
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
        let mut game = Game::new();
        game.play(40.0, 0.35, 2.0, Some(0.10), Pace::Moving);
        assert_eq!(game.sense.pace, Pace::Moving, "{:?}", game.sense.level);
    }

    #[test]
    fn an_even_game_stays_in_the_middle() {
        let mut game = Game::new();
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
        let mut game = Game::new();
        game.play(120.0, 0.05, 0.05, Some(0.01), Pace::Quiet);
        assert_eq!(game.sense.pace, Pace::Quiet);
        // Loud music from start to end is not a fight.
        let mut game = Game::new();
        game.play(120.0, 5.0, 0.0, Some(0.06), Pace::Moving);
        assert_ne!(game.sense.pace, Pace::Action);
    }

    #[test]
    fn another_game_starts_fresh() {
        let mut game = Game::new();
        game.play(60.0, 0.05, 0.1, Some(0.02), Pace::Quiet);
        assert!(game.sense.loudness.total > 30.0);
        assert!(!game.sense.follow("anything.exe"));
        assert!(game.sense.loudness.total > 30.0, "the same game goes on");
        assert!(game.sense.follow("other.exe"));
        assert_eq!(game.sense.loudness.total, 0.0);
        assert_eq!(game.sense.pace, Pace::Moving);
    }

    /// Two rows of numbers from a real game: loudness every 50 ms and movement every 250 ms.
    /// `quieter` turns the game down by that many decibels.
    fn replay(rows: &str, quieter: f32, mut seen: impl FnMut(f32, Reading)) {
        let mut lines = rows.lines().map(|line| {
            (0..line.len() / 2)
                .map(|at| f32::from(u8::from_str_radix(&line[at * 2..at * 2 + 2], 16).unwrap()))
                .collect::<Vec<_>>()
        });
        let (sound, motion) = (lines.next().unwrap(), lines.next().unwrap());
        let mut sense = Sense::default();
        sense.follow("game.exe");
        let start = Instant::now();
        for (tick, level) in sound.into_iter().enumerate() {
            let now = start + SOUND_INTERVAL * tick as u32;
            let peak = if level > 0.0 {
                level / 2.0 - 80.0 - quieter
            } else {
                -200.0
            };
            sense.hear(now, 10_f32.powf(peak / 20.0));
            if tick % 5 == 0 {
                sense.see(now, motion[tick / 5] / 250.0);
                if let Some(reading) = sense.update(now) {
                    seen(tick as f32 / 20.0, reading);
                }
            }
        }
    }

    /// How much of a stretch of a recorded game was read as each pace.
    fn shares(rows: &str, quieter: f32, from: f32, to: f32) -> [f32; 3] {
        let mut counts = [0.0; 3];
        replay(rows, quieter, |time, reading| {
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
        let duel = include_str!("../tests/action/shooter-duel.txt");
        let puzzle = include_str!("../tests/action/puzzle.txt");
        let adventure = include_str!("../tests/action/adventure.txt");
        let skiing = include_str!("../tests/action/ski-race.txt");
        let racing = include_str!("../tests/action/car-race.txt");
        let space = include_str!("../tests/action/space-shooter.txt");
        let soundtrack = include_str!("../tests/action/soundtrack.txt");
        // The same at normal volume and turned far down.
        for quieter in [0.0, 12.0, 24.0] {
            let read = |rows, from, to| shares(rows, quieter, from, to);
            // Fights, a walk through empty corridors, then the next fights.
            assert!(read(doom, 15.0, 60.0)[ACTION] > 0.95, "{quieter}");
            assert!(read(doom, 104.0, 111.0)[ACTION] == 0.0, "{quieter}");
            assert!(read(doom, 126.0, 147.0)[ACTION] > 0.95, "{quieter}");
            // Five players fight without a break.
            assert!(read(arena, 20.0, 165.0)[ACTION] > 0.85, "{quieter}");
            // Two players meet, separate and meet again. The game wrote down every hit.
            for (first, last) in [(38.2, 47.4), (85.2, 88.5), (103.8, 107.2), (129.5, 132.2)] {
                assert!(
                    read(duel, first + 1.5, last)[ACTION] > 0.5,
                    "{quieter} {first}"
                );
            }
            assert!(read(duel, 6.0, 22.0)[ACTION] == 0.0, "{quieter}");
            assert!(read(duel, 71.0, 75.0)[ACTION] == 0.0, "{quieter}");
            // Nothing in a slow puzzle is a fight, however loud its music is.
            assert!(read(puzzle, 10.0, 138.0)[QUIET] > 0.95, "{quieter}");
            // A long conversation.
            assert!(read(adventure, 45.0, 80.0)[QUIET] > 0.95, "{quieter}");
            // A downhill race, then the results with the penguin standing still.
            assert!(read(skiing, 30.0, 80.0)[ACTION] > 0.9, "{quieter}");
            assert!(read(skiing, 95.0, 135.0)[QUIET] > 0.95, "{quieter}");
            // The first minute is a race, then the car stands in the garage.
            assert!(read(racing, 70.0, 145.0)[QUIET] > 0.95, "{quieter}");
            // The game is over after half a minute and only the text blinks.
            assert!(read(space, 60.0, 145.0)[QUIET] > 0.95, "{quieter}");
            // Walking around under a soundtrack, with three fights.
            assert!(read(soundtrack, 10.0, 60.0)[ACTION] == 0.0, "{quieter}");
            assert!(read(soundtrack, 63.0, 78.0)[ACTION] > 0.9, "{quieter}");
            assert!(read(soundtrack, 88.0, 123.0)[ACTION] == 0.0, "{quieter}");
            assert!(read(soundtrack, 140.0, 205.0)[ACTION] < 0.1, "{quieter}");
            assert!(read(soundtrack, 208.0, 230.0)[ACTION] > 0.9, "{quieter}");
        }
        assert!(shares(racing, 0.0, 22.0, 58.0)[ACTION] > 0.9);
    }

    /// A new fight in the duel is noticed soon after the first hit that the game wrote down.
    #[test]
    fn a_recorded_fight_is_noticed_within_seconds() {
        let duel = include_str!("../tests/action/shooter-duel.txt");
        let mut readings = Vec::new();
        replay(duel, 0.0, |time, reading| {
            readings.push((time, reading.pace))
        });
        for hit in [38.2, 77.1, 129.5, 146.3] {
            let noticed = readings
                .iter()
                .find(|(time, pace)| *time >= hit - 1.0 && *pace == Pace::Action)
                .map(|(time, _)| time - hit);
            assert!(
                noticed.is_some_and(|wait| wait <= 3.0),
                "{hit}: {noticed:?}"
            );
        }
    }

    #[cfg(target_os = "linux")]
    pub(crate) fn readings(rows: &str) -> Vec<(f32, Reading)> {
        let mut result = Vec::new();
        replay(rows, 0.0, |time, reading| result.push((time, reading)));
        result
    }

    /// Show how recorded games are read, at three volumes. One character is one second.
    #[test]
    #[ignore = "Needs BARDWIDTH_ACTION_DIR with recorded numbers"]
    fn show_recorded_games() {
        let folder = std::env::var_os("BARDWIDTH_ACTION_DIR").unwrap();
        let mut files: Vec<_> = std::fs::read_dir(folder)
            .unwrap()
            .map(|entry| entry.unwrap().path())
            .filter(|path| path.extension().is_some_and(|kind| kind == "txt"))
            .collect();
        files.sort();
        for file in files {
            let rows = std::fs::read_to_string(&file).unwrap();
            for quieter in [0.0, 12.0, 24.0] {
                let (mut level, mut pace) = (String::new(), String::new());
                replay(&rows, quieter, |time, reading| {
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
                println!("{name:<16}{level}\n{:<16}{pace}", format!("-{quieter} dB"));
            }
        }
    }

    #[test]
    fn the_mark_stays_in_the_part_that_is_lit() {
        for pace in [Pace::Quiet, Pace::Moving, Pace::Action] {
            let mut last = 0.0;
            for step in 0..=20 {
                let reading = Reading {
                    pace,
                    level: step as f32 / 20.0,
                    ..Reading::default()
                };
                let place = reading.position();
                let part = pace as u8 as f32 / 3.0;
                assert!((part..part + 1.0 / 3.0).contains(&place), "{reading:?}");
                assert!(place >= last, "more action never moves the mark back");
                last = place;
            }
        }
    }

    #[test]
    fn missing_signals_end_the_estimate() {
        let mut game = Game::new();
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
