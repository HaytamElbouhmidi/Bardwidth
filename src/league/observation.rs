//! Bardwidth v0.20.0 | Local match evidence with original timestamps and expiry.

use crate::profile::Situation;
use std::time::Instant;

// The non-Windows adapter preserves the typed API and returns no observations.
#[cfg_attr(not(any(windows, test)), allow(dead_code))]
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum PlayerState {
    Alive,
    Dead,
    Respawning,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct PlayerScores {
    pub kills: u32,
    pub deaths: u32,
    pub assists: u32,
    pub creep_score: u32,
}

#[cfg_attr(not(any(windows, test)), allow(dead_code))]
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum CueReason {
    PlayerDeath,
    RespawnTimer,
    ConfirmedLowHealth,
    HealthLoss,
    ChampionTakedown,
    ScoreTakedown,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct LeagueCue {
    pub situation: Situation,
    pub observed_at: Instant,
    pub expires_at: Instant,
    pub reason: CueReason,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct LeagueObservation {
    /// The request start, never the later response or UI polling time.
    pub observed_at: Instant,
    pub expires_at: Instant,
    pub sequence: u64,
    /// A local continuity generation, not a Riot match identifier.
    pub match_epoch: u64,
    pub game_time: f64,
    pub health_fraction: Option<f32>,
    pub player_state: PlayerState,
    pub respawn_seconds: Option<f32>,
    pub scores: Option<PlayerScores>,
    pub cue: Option<LeagueCue>,
}

impl LeagueObservation {
    pub fn is_fresh(&self, now: Instant) -> bool {
        self.observed_at <= now && now < self.expires_at
    }
}
