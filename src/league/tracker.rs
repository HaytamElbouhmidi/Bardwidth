//! Bardwidth v0.20.1 | Preserve the newest local evidence without historical event replay.

use super::protocol::{Health, Snapshot};
use super::{CueReason, LeagueCue, LeagueObservation, PlayerState};
use crate::profile::Situation;
use std::time::{Duration, Instant};

pub(super) const MAX_SAMPLE_AGE: Duration = Duration::from_millis(1500);
const LOW_HEALTH_CONFIRMATION: Duration = Duration::from_millis(400);
const COMBAT_HOLD: Duration = Duration::from_millis(1500);
const RECOVERY_HOLD: Duration = Duration::from_millis(2500);
const DAMAGE_WINDOW: Duration = Duration::from_millis(1000);
const LOW_HEALTH: f32 = 0.30;
const RECOVERED_HEALTH: f32 = 0.45;
const MAX_GAME_GAP: f64 = 2.0;

#[derive(Default)]
pub(super) struct Tracker {
    previous: Option<(Instant, Snapshot)>,
    latest: Option<LeagueObservation>,
    event_cursor: Option<u64>,
    using_event_history: bool,
    seed_game_time: f64,
    low_since: Option<Instant>,
    low_confirmed: bool,
    combat: Option<LeagueCue>,
    recovery: Option<LeagueCue>,
    damage_baseline: Option<(Instant, Health)>,
    sequence: u64,
    match_epoch: u64,
}

impl Tracker {
    pub fn reset(&mut self) {
        self.previous = None;
        self.latest = None;
        self.event_cursor = None;
        self.using_event_history = false;
        self.low_since = None;
        self.low_confirmed = false;
        self.combat = None;
        self.recovery = None;
        self.damage_baseline = None;
        self.match_epoch = self.match_epoch.wrapping_add(1);
    }

    pub fn current(&self, now: Instant) -> Option<LeagueObservation> {
        let mut observation = self.latest.filter(|value| value.is_fresh(now))?;
        observation.cue = observation
            .cue
            .filter(|cue| cue.observed_at <= now && now < cue.expires_at);
        Some(observation)
    }

    pub fn accept(&mut self, snapshot: Snapshot, observed_at: Instant, received_at: Instant) {
        if observed_at > received_at
            || received_at.saturating_duration_since(observed_at) >= MAX_SAMPLE_AGE
            || self
                .previous
                .as_ref()
                .is_some_and(|(time, _)| observed_at <= *time)
        {
            return;
        }
        let event_max = snapshot.events.iter().map(|event| event.id).max();
        let discontinuity = self.previous.as_ref().is_none_or(|(time, previous)| {
            previous.identity != snapshot.identity
                || snapshot.game_time < previous.game_time
                || observed_at.saturating_duration_since(*time) >= MAX_SAMPLE_AGE
                || snapshot.game_time - previous.game_time > MAX_GAME_GAP
                || matches!((previous.scores, snapshot.scores), (Some(old), Some(new))
                    if new.kills < old.kills || new.deaths < old.deaths || new.assists < old.assists)
                || matches!((self.event_cursor, event_max), (Some(old), Some(new)) if new < old)
        });
        // A paused or cached game clock cannot refresh a previously accepted sample.
        if self.previous.as_ref().is_some_and(|(_, previous)| {
            previous.identity == snapshot.identity && previous.game_time == snapshot.game_time
        }) {
            return;
        }
        if discontinuity {
            self.reset();
            self.seed_game_time = snapshot.game_time;
            self.event_cursor = event_max;
        }
        if snapshot.event_history_available && !self.using_event_history {
            // Event identifiers are authoritative once this response series supplies them.
            // Seed the first history so prior score-only evidence cannot be replayed.
            self.using_event_history = true;
            self.seed_game_time = snapshot.game_time;
            self.event_cursor = event_max;
        }

        let previous = self.previous.as_ref().map(|(_, value)| value);
        let was_alive = previous.is_some_and(|value| value.player_state == PlayerState::Alive);
        let revived = previous.is_some_and(|value| value.player_state != PlayerState::Alive)
            && snapshot.player_state == PlayerState::Alive;
        let dead = snapshot.player_state != PlayerState::Alive;
        let recovered_health = self.low_confirmed
            && snapshot
                .health
                .is_some_and(|health| health.fraction() >= RECOVERED_HEALTH);
        if dead || revived {
            self.low_since = None;
            self.low_confirmed = false;
            self.combat = None;
            self.recovery = None;
            self.damage_baseline = None;
        }
        if !dead && (revived || recovered_health) {
            self.recovery = Some(cue(
                Situation::Recovery,
                if revived {
                    CueReason::PlayerRevived
                } else {
                    CueReason::HealthRecovered
                },
                observed_at,
                RECOVERY_HOLD,
            ));
        }

        if !dead && !discontinuity && !revived {
            let recent_event = snapshot
                .events
                .iter()
                .filter(|event| {
                    self.event_cursor.is_none_or(|cursor| event.id > cursor)
                        && event.local_takedown
                        && event.time > self.seed_game_time
                        && snapshot.game_time - event.time < COMBAT_HOLD.as_secs_f64()
                })
                .max_by(|a, b| a.time.total_cmp(&b.time));
            let event_cue = recent_event.and_then(|event| {
                let age = Duration::try_from_secs_f64(snapshot.game_time - event.time).ok()?;
                let origin = observed_at.checked_sub(age)?;
                Some(cue(
                    Situation::Combat,
                    CueReason::ChampionTakedown,
                    origin,
                    COMBAT_HOLD,
                ))
            });
            let score_increased = !self.using_event_history
                && previous.is_some_and(|old| {
                    matches!((old.scores, snapshot.scores), (Some(before), Some(after))
                    if after.deaths == before.deaths
                    && (after.kills > before.kills || after.assists > before.assists))
                });
            let health_loss = previous.is_some_and(|old| {
                old.player_state == PlayerState::Alive
                    && matches!((old.health, snapshot.health), (Some(before), Some(after))
                    if material_loss(before, after)
                        || after.current < before.current
                            && self.damage_baseline.is_some_and(|(time, baseline)| {
                                observed_at.saturating_duration_since(time) <= DAMAGE_WINDOW
                                    && material_loss(baseline, after)
                            }))
            });
            if health_loss {
                self.damage_baseline = snapshot.health.map(|health| (observed_at, health));
            }
            let sample_cue = if score_increased {
                Some(cue(
                    Situation::Combat,
                    CueReason::ScoreTakedown,
                    observed_at,
                    COMBAT_HOLD,
                ))
            } else if health_loss {
                Some(cue(
                    Situation::Combat,
                    CueReason::HealthLoss,
                    observed_at,
                    COMBAT_HOLD,
                ))
            } else {
                None
            };
            let new_combat = match (event_cue, sample_cue) {
                (Some(event), Some(sample)) if sample.observed_at > event.observed_at => {
                    Some(sample)
                }
                (Some(event), _) => Some(event),
                (None, sample) => sample,
            };
            if let Some(new) = new_combat
                && self
                    .combat
                    .is_none_or(|old| new.observed_at > old.observed_at)
            {
                self.combat = Some(new);
                self.recovery = None;
            }
        }
        if let Some(maximum) = event_max {
            self.event_cursor = Some(self.event_cursor.map_or(maximum, |old| old.max(maximum)));
        }
        let fraction = snapshot.health.map(Health::fraction);
        if !dead {
            match fraction {
                Some(value) if value > 0.0 && value < RECOVERED_HEALTH => {
                    if value <= LOW_HEALTH {
                        let since = *self.low_since.get_or_insert(observed_at);
                        self.low_confirmed |=
                            observed_at.saturating_duration_since(since) >= LOW_HEALTH_CONFIRMATION;
                    } else if !self.low_confirmed {
                        self.low_since = None;
                    }
                }
                _ => {
                    self.low_since = None;
                    self.low_confirmed = false;
                }
            }
        }
        let confirmed = if dead {
            let respawning = snapshot.player_state == PlayerState::Respawning && !was_alive;
            Some(cue(
                if respawning {
                    Situation::Respawning
                } else {
                    Situation::Death
                },
                if respawning {
                    CueReason::RespawnTimer
                } else {
                    CueReason::PlayerDeath
                },
                observed_at,
                MAX_SAMPLE_AGE,
            ))
        } else if self.low_confirmed {
            self.recovery = None;
            Some(cue(
                Situation::LowHealth,
                CueReason::ConfirmedLowHealth,
                observed_at,
                MAX_SAMPLE_AGE,
            ))
        } else {
            self.combat
                .filter(|value| observed_at < value.expires_at)
                .or(self.recovery.filter(|value| observed_at < value.expires_at))
        };
        if !dead {
            if let Some(health) = snapshot.health {
                let healed = previous.is_some_and(|before| {
                    before
                        .health
                        .is_some_and(|old| health.current > old.current)
                });
                if healed
                    || self.damage_baseline.is_none_or(|(time, baseline)| {
                        observed_at.saturating_duration_since(time) >= DAMAGE_WINDOW
                            || (baseline.maximum - health.maximum).abs() > baseline.maximum * 0.01
                    })
                {
                    self.damage_baseline = Some((observed_at, health));
                }
            } else {
                self.damage_baseline = None;
            }
        }
        self.sequence = self.sequence.wrapping_add(1);
        self.latest = Some(LeagueObservation {
            observed_at,
            expires_at: observed_at + MAX_SAMPLE_AGE,
            sequence: self.sequence,
            match_epoch: self.match_epoch,
            game_time: snapshot.game_time,
            health_fraction: fraction,
            player_state: snapshot.player_state,
            respawn_seconds: snapshot.respawn_seconds,
            scores: snapshot.scores,
            cue: confirmed,
        });
        self.previous = Some((observed_at, snapshot));
    }
}

fn cue(situation: Situation, reason: CueReason, observed_at: Instant, hold: Duration) -> LeagueCue {
    LeagueCue {
        situation,
        reason,
        observed_at,
        expires_at: observed_at + hold,
    }
}

fn material_loss(before: Health, after: Health) -> bool {
    before.current > 0.0
        && after.current > 0.0
        && (before.maximum - after.maximum).abs() <= before.maximum * 0.01
        && before.current - after.current >= (before.maximum * 0.05).max(20.0)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::league::protocol::{fixtures, parse_snapshot};
    use serde_json::{Value, json};

    fn snapshot(time: f64, health: f64) -> Snapshot {
        decode(fixtures::response(time, health))
    }

    fn without_history(time: f64, health: f64) -> Snapshot {
        let mut value = fixtures::response(time, health);
        value.as_object_mut().unwrap().remove("events");
        decode(value)
    }

    fn decode(value: Value) -> Snapshot {
        parse_snapshot(&serde_json::to_vec(&value).unwrap()).unwrap()
    }

    fn accept(
        tracker: &mut Tracker,
        base: Instant,
        offset: u64,
        value: Snapshot,
    ) -> LeagueObservation {
        let time = base + Duration::from_millis(offset);
        tracker.accept(value, time, time + Duration::from_millis(25));
        tracker.current(time + Duration::from_millis(25)).unwrap()
    }

    fn kill(time: f64, id: u64, event_time: f64) -> Snapshot {
        let mut value = fixtures::response(time, 800.0);
        value["events"]["Events"]
            .as_array_mut()
            .unwrap()
            .push(json!({
                "EventID": id, "EventName": "ChampionKill", "EventTime": event_time,
                "KillerName": "Local Player#TEST"
            }));
        decode(value)
    }

    #[test]
    fn connecting_mid_match_seeds_history_and_new_local_events_expire_once() {
        let now = Instant::now();
        let mut tracker = Tracker::default();
        assert!(
            accept(&mut tracker, now, 0, kill(30.0, 10, 29.8))
                .cue
                .is_none()
        );
        assert!(
            accept(&mut tracker, now, 500, kill(30.5, 10, 29.8))
                .cue
                .is_none()
        );
        let fresh = accept(&mut tracker, now, 1000, kill(31.0, 11, 30.9));
        let cue = fresh.cue.unwrap();
        assert_eq!(cue.reason, CueReason::ChampionTakedown);
        assert_eq!(cue.situation, Situation::Combat);
        let repeated = accept(&mut tracker, now, 1500, kill(31.5, 11, 30.9))
            .cue
            .unwrap();
        assert_eq!(repeated, cue);
        for (offset, time) in [(2000, 32.0), (2500, 32.5), (3000, 33.0)] {
            accept(&mut tracker, now, offset, kill(time, 11, 30.9));
        }
        assert!(
            tracker
                .current(now + Duration::from_millis(3025))
                .unwrap()
                .cue
                .is_none()
        );
    }

    #[test]
    fn frozen_clock_stale_requests_and_old_delivery_do_not_renew_evidence() {
        let now = Instant::now();
        let mut tracker = Tracker::default();
        let first = accept(&mut tracker, now, 0, snapshot(20.0, 800.0));
        tracker.accept(
            snapshot(20.0, 700.0),
            now + Duration::from_millis(500),
            now + Duration::from_millis(525),
        );
        let frozen = tracker.current(now + Duration::from_millis(525)).unwrap();
        assert_eq!(frozen.observed_at, first.observed_at);
        assert_eq!(frozen.sequence, first.sequence);
        assert!(tracker.current(now + MAX_SAMPLE_AGE).is_none());
        tracker.accept(snapshot(21.0, 600.0), now, now + MAX_SAMPLE_AGE);
        assert!(tracker.current(now + MAX_SAMPLE_AGE).is_none());
        tracker.accept(
            snapshot(21.0, 600.0),
            now + Duration::from_secs(3),
            now + Duration::from_secs(2),
        );
        assert!(tracker.current(now + Duration::from_secs(2)).is_none());
    }

    #[test]
    fn health_loss_is_material_and_stable_depletion_never_retriggers() {
        let now = Instant::now();
        let mut tracker = Tracker::default();
        accept(&mut tracker, now, 0, snapshot(10.0, 900.0));
        let loss = accept(&mut tracker, now, 500, snapshot(10.5, 830.0))
            .cue
            .unwrap();
        assert_eq!(loss.reason, CueReason::HealthLoss);
        for offset in [1000, 1500, 2000, 2500] {
            let observed = accept(
                &mut tracker,
                now,
                offset,
                snapshot(10.0 + offset as f64 / 1000.0, 830.0),
            );
            if let Some(cue) = observed.cue {
                assert_eq!(cue, loss);
            }
        }
        assert!(
            tracker
                .current(now + Duration::from_millis(2525))
                .unwrap()
                .cue
                .is_none()
        );
        assert!(
            accept(&mut tracker, now, 3000, snapshot(13.0, 950.0))
                .cue
                .is_none()
        );
        assert!(
            accept(&mut tracker, now, 3500, snapshot(13.5, 940.0))
                .cue
                .is_none()
        );
        let mut resized = snapshot(14.0, 700.0);
        resized.health.as_mut().unwrap().maximum = 800.0;
        assert!(accept(&mut tracker, now, 4000, resized).cue.is_none());
    }

    #[test]
    fn fresh_damage_is_not_hidden_by_a_delayed_takedown() {
        let now = Instant::now();
        let mut tracker = Tracker::default();
        accept(&mut tracker, now, 0, snapshot(30.0, 900.0));
        let earlier = accept(&mut tracker, now, 500, snapshot(30.5, 830.0))
            .cue
            .unwrap();
        assert_eq!(earlier.observed_at, now + Duration::from_millis(500));

        let mut overlap = kill(31.0, 1, 30.2);
        overlap.health.as_mut().unwrap().current = 760.0;
        let newest = accept(&mut tracker, now, 1000, overlap).cue.unwrap();
        assert_eq!(newest.situation, Situation::Combat);
        assert_eq!(newest.reason, CueReason::HealthLoss);
        assert_eq!(newest.observed_at, now + Duration::from_millis(1000));
        assert_eq!(newest.expires_at, newest.observed_at + COMBAT_HOLD);
        assert_eq!(COMBAT_HOLD, Duration::from_millis(1500));
    }

    #[test]
    fn overlap_evidence_expires_without_renewal_from_repeated_history_or_health() {
        let now = Instant::now();
        let mut tracker = Tracker::default();
        accept(&mut tracker, now, 0, snapshot(30.0, 900.0));
        let first = accept(&mut tracker, now, 500, kill(30.5, 1, 30.2))
            .cue
            .unwrap();
        assert_eq!(first.reason, CueReason::HealthLoss);
        assert_eq!(first.observed_at, now + Duration::from_millis(500));
        assert_eq!(first.expires_at, now + Duration::from_millis(2000));
        for offset in [1000, 1500, 2000, 2500] {
            let repeated = accept(
                &mut tracker,
                now,
                offset,
                kill(30.0 + offset as f64 / 1000.0, 1, 30.2),
            );
            if offset < 2000 {
                assert_eq!(repeated.cue, Some(first));
            } else {
                assert!(repeated.cue.is_none());
            }
        }
    }

    #[test]
    fn sustained_small_hits_accumulate_only_across_a_fresh_short_damage_window() {
        let now = Instant::now();
        let mut tracker = Tracker::default();
        accept(&mut tracker, now, 0, snapshot(20.0, 900.0));
        assert!(
            accept(&mut tracker, now, 500, snapshot(20.5, 870.0))
                .cue
                .is_none()
        );
        let damage = accept(&mut tracker, now, 1000, snapshot(21.0, 840.0))
            .cue
            .unwrap();
        assert_eq!(damage.reason, CueReason::HealthLoss);
        for offset in [1500, 2000] {
            let current = accept(
                &mut tracker,
                now,
                offset,
                snapshot(20.0 + offset as f64 / 1000.0, 840.0),
            );
            assert_eq!(current.cue, Some(damage));
        }
        assert!(
            accept(&mut tracker, now, 2500, snapshot(22.5, 840.0))
                .cue
                .is_none()
        );
        accept(&mut tracker, now, 3000, snapshot(23.0, 900.0));
        assert!(
            accept(&mut tracker, now, 3500, snapshot(23.5, 870.0))
                .cue
                .is_none()
        );
        assert!(
            accept(&mut tracker, now, 5500, snapshot(25.5, 840.0))
                .cue
                .is_none()
        );
    }

    #[test]
    fn aram_shaped_payload_tracks_fast_revival_without_renewing_old_recovery() {
        let now = Instant::now();
        let mut tracker = Tracker::default();
        // The documented response fields work without a mode-specific name or HUD.
        let initial = decode(fixtures::response(600.0, 800.0));
        assert_eq!(initial.identity.mode, "aram");
        accept(&mut tracker, now, 0, initial);
        let mut dead = fixtures::response(600.5, 0.0);
        dead["allPlayers"][0]["isDead"] = json!(true);
        dead["allPlayers"][0]["respawnTimer"] = json!(0.5);
        assert_eq!(
            accept(&mut tracker, now, 500, decode(dead))
                .cue
                .unwrap()
                .situation,
            Situation::Death
        );
        let recovery = accept(&mut tracker, now, 1000, snapshot(601.0, 1000.0))
            .cue
            .unwrap();
        assert_eq!(recovery.reason, CueReason::PlayerRevived);
        for offset in [1500, 2000, 2500, 3000] {
            assert_eq!(
                accept(
                    &mut tracker,
                    now,
                    offset,
                    snapshot(600.0 + offset as f64 / 1000.0, 1000.0),
                )
                .cue,
                Some(recovery)
            );
        }
        assert!(
            accept(&mut tracker, now, 3500, snapshot(603.5, 1000.0))
                .cue
                .is_none()
        );
    }

    #[test]
    fn low_health_requires_fresh_confirmation_and_has_a_recovery_band() {
        let now = Instant::now();
        let mut tracker = Tracker::default();
        assert!(
            accept(&mut tracker, now, 0, snapshot(20.0, 250.0))
                .cue
                .is_none()
        );
        assert_eq!(
            accept(&mut tracker, now, 500, snapshot(20.5, 250.0))
                .cue
                .unwrap()
                .situation,
            Situation::LowHealth
        );
        assert_eq!(
            accept(&mut tracker, now, 1000, snapshot(21.0, 350.0))
                .cue
                .unwrap()
                .situation,
            Situation::LowHealth
        );
        assert_eq!(
            accept(&mut tracker, now, 1500, snapshot(21.5, 500.0))
                .cue
                .unwrap()
                .reason,
            CueReason::HealthRecovered
        );
        assert!(
            accept(&mut tracker, now, 4000, snapshot(24.0, 250.0))
                .cue
                .is_none()
        );
        assert_eq!(
            accept(&mut tracker, now, 4500, snapshot(24.5, 250.0))
                .cue
                .unwrap()
                .situation,
            Situation::LowHealth
        );
    }

    #[test]
    fn death_is_immediate_respawn_has_precedence_and_revival_discards_old_combat() {
        let now = Instant::now();
        let mut tracker = Tracker::default();
        accept(&mut tracker, now, 0, snapshot(20.0, 800.0));
        let mut dead = fixtures::response(20.5, 0.0);
        dead["allPlayers"][0]["isDead"] = json!(true);
        dead["allPlayers"][0]["respawnTimer"] = json!(20.0);
        let first = accept(&mut tracker, now, 500, decode(dead.clone()));
        assert_eq!(first.cue.unwrap().situation, Situation::Death);
        dead["gameData"]["gameTime"] = json!(21.0);
        dead["allPlayers"][0]["respawnTimer"] = json!(19.5);
        assert_eq!(
            accept(&mut tracker, now, 1000, decode(dead))
                .cue
                .unwrap()
                .situation,
            Situation::Respawning
        );
        assert_eq!(
            accept(&mut tracker, now, 1500, snapshot(21.5, 1000.0))
                .cue
                .unwrap()
                .reason,
            CueReason::PlayerRevived
        );
    }

    #[test]
    fn match_rewind_identity_change_reset_and_reconnect_do_not_replay_old_events() {
        let now = Instant::now();
        let mut tracker = Tracker::default();
        let old = accept(&mut tracker, now, 0, kill(100.0, 20, 99.9));
        let reset = accept(&mut tracker, now, 500, kill(1.0, 1, 0.9));
        assert_ne!(old.match_epoch, reset.match_epoch);
        assert!(reset.cue.is_none());
        let mut changed = kill(1.5, 2, 1.4);
        changed.identity.champion = "garen".into();
        assert!(accept(&mut tracker, now, 1000, changed).cue.is_none());
        assert!(
            accept(&mut tracker, now, 4000, kill(4.5, 5, 4.4))
                .cue
                .is_none()
        );
        tracker.reset();
        assert!(tracker.current(now + Duration::from_millis(4025)).is_none());
        assert!(
            accept(&mut tracker, now, 4500, kill(5.0, 6, 4.9))
                .cue
                .is_none()
        );
    }

    #[test]
    fn local_score_deltas_are_not_initial_history_or_minion_farming() {
        let now = Instant::now();
        let mut tracker = Tracker::default();
        let mut first = without_history(100.0, 800.0);
        first.scores.as_mut().unwrap().kills = 10;
        assert!(accept(&mut tracker, now, 0, first.clone()).cue.is_none());
        first.game_time = 100.5;
        first.scores.as_mut().unwrap().creep_score = 100;
        assert!(accept(&mut tracker, now, 500, first.clone()).cue.is_none());
        first.game_time = 101.0;
        first.scores.as_mut().unwrap().assists = 1;
        assert_eq!(
            accept(&mut tracker, now, 1000, first).cue.unwrap().reason,
            CueReason::ScoreTakedown
        );
    }

    #[test]
    fn event_evidence_is_not_renewed_by_delayed_scores_or_missing_history() {
        let now = Instant::now();
        let mut tracker = Tracker::default();
        accept(&mut tracker, now, 0, snapshot(30.0, 800.0));
        let original = accept(&mut tracker, now, 500, kill(30.5, 1, 30.4))
            .cue
            .unwrap();
        let mut delayed_score = kill(31.0, 1, 30.4);
        delayed_score.scores.as_mut().unwrap().kills = 1;
        assert_eq!(
            accept(&mut tracker, now, 1000, delayed_score).cue,
            Some(original)
        );
        let mut omitted = without_history(31.5, 800.0);
        omitted.scores.as_mut().unwrap().kills = 2;
        assert_eq!(
            accept(&mut tracker, now, 1500, omitted.clone()).cue,
            Some(original)
        );
        omitted.game_time = 32.0;
        assert!(accept(&mut tracker, now, 2000, omitted).cue.is_none());
        let mut next = kill(32.5, 2, 32.4);
        next.scores.as_mut().unwrap().kills = 2;
        let fresh = accept(&mut tracker, now, 2500, next).cue.unwrap();
        assert_eq!(fresh.reason, CueReason::ChampionTakedown);
        assert!(fresh.observed_at > original.expires_at);
    }

    #[test]
    fn score_fallback_is_not_replayed_when_event_history_first_appears() {
        let now = Instant::now();
        let mut tracker = Tracker::default();
        accept(&mut tracker, now, 0, without_history(30.0, 800.0));
        let mut scored = without_history(30.5, 800.0);
        scored.scores.as_mut().unwrap().kills = 1;
        let original = accept(&mut tracker, now, 500, scored).cue.unwrap();
        assert_eq!(original.reason, CueReason::ScoreTakedown);
        let mut history = kill(31.0, 1, 30.4);
        history.scores.as_mut().unwrap().kills = 1;
        assert_eq!(
            accept(&mut tracker, now, 1000, history.clone()).cue,
            Some(original)
        );
        history.game_time = 31.5;
        assert_eq!(
            accept(&mut tracker, now, 1500, history.clone()).cue,
            Some(original)
        );
        history.game_time = 32.0;
        assert!(accept(&mut tracker, now, 2000, history).cue.is_none());
    }

    #[test]
    fn first_history_time_floor_rejects_delayed_pre_switch_events() {
        for empty_history in [false, true] {
            let now = Instant::now();
            let mut tracker = Tracker::default();
            accept(&mut tracker, now, 0, without_history(30.0, 800.0));
            let mut scored = without_history(30.5, 800.0);
            scored.scores.as_mut().unwrap().kills = 1;
            let original = accept(&mut tracker, now, 500, scored).cue.unwrap();
            let mut first_history = snapshot(30.8, 800.0);
            first_history.scores.as_mut().unwrap().kills = 1;
            if empty_history {
                first_history.events.clear();
            }
            assert_eq!(
                accept(&mut tracker, now, 1000, first_history).cue,
                Some(original)
            );
            let mut delayed = kill(31.0, 1, 30.6);
            delayed.scores.as_mut().unwrap().kills = 1;
            assert_eq!(
                accept(&mut tracker, now, 1500, delayed.clone()).cue,
                Some(original)
            );
            delayed.game_time = 31.5;
            assert!(accept(&mut tracker, now, 2000, delayed).cue.is_none());
            let mut later = kill(32.0, 2, 31.9);
            later.scores.as_mut().unwrap().kills = 1;
            let fresh = accept(&mut tracker, now, 2500, later).cue.unwrap();
            assert_eq!(fresh.reason, CueReason::ChampionTakedown);
            assert!(fresh.observed_at > original.expires_at);
        }
    }

    #[test]
    fn expired_new_events_and_available_empty_history_do_not_become_score_cues() {
        let now = Instant::now();
        let mut tracker = Tracker::default();
        for offset in [0, 500, 1000, 1500] {
            accept(
                &mut tracker,
                now,
                offset,
                snapshot(30.0 + offset as f64 / 1000.0, 800.0),
            );
        }
        assert!(
            accept(&mut tracker, now, 2000, kill(32.0, 1, 30.1))
                .cue
                .is_none()
        );
        let mut delayed_score = kill(32.5, 1, 30.1);
        delayed_score.scores.as_mut().unwrap().kills = 1;
        assert!(accept(&mut tracker, now, 2500, delayed_score).cue.is_none());

        let mut empty = fixtures::response(50.0, 800.0);
        empty["events"] = json!({"Events": []});
        tracker.reset();
        accept(&mut tracker, now, 3000, decode(empty.clone()));
        empty["gameData"]["gameTime"] = json!(50.5);
        empty["allPlayers"][0]["scores"]["kills"] = json!(1);
        assert!(accept(&mut tracker, now, 3500, decode(empty)).cue.is_none());
    }

    #[test]
    fn newly_available_scores_seed_a_baseline_without_historical_action() {
        let now = Instant::now();
        let mut tracker = Tracker::default();
        let mut unavailable = without_history(30.0, 800.0);
        unavailable.scores = None;
        accept(&mut tracker, now, 0, unavailable);
        let mut appeared = without_history(30.5, 800.0);
        appeared.scores.as_mut().unwrap().kills = 20;
        assert!(
            accept(&mut tracker, now, 500, appeared.clone())
                .cue
                .is_none()
        );
        appeared.game_time = 31.0;
        appeared.scores.as_mut().unwrap().assists = 1;
        assert_eq!(
            accept(&mut tracker, now, 1000, appeared)
                .cue
                .unwrap()
                .reason,
            CueReason::ScoreTakedown
        );
    }
}
