//! Bardwidth v0.20.0 | Fresh local League match observations with bounded evidence.

mod observation;
#[cfg(any(windows, test))]
mod protocol;
#[cfg(any(windows, test))]
mod tracker;

#[cfg(any(windows, test))]
pub use observation::{CueReason, LeagueCue, PlayerScores};
pub use observation::{LeagueObservation, PlayerState};

#[cfg(windows)]
mod windows;
#[cfg(windows)]
pub use windows::LeagueHealth;

#[cfg(not(windows))]
#[derive(Default)]
pub struct LeagueHealth {
    _unsupported: (),
}

#[cfg(not(windows))]
impl LeagueHealth {
    pub fn observe(&mut self, _: bool) -> Option<LeagueObservation> {
        None
    }

    pub fn reset(&mut self) {}

    /// Compatibility for the former optional health-only integration.
    pub fn update(&mut self, enabled: bool) -> Option<f32> {
        self.observe(enabled)?.health_fraction
    }
}

#[cfg(test)]
mod tests {
    use super::protocol::parse_health;

    #[test]
    fn health_is_current_over_max() {
        let payload = br#"{"championStats":{"currentHealth":25.0,"maxHealth":100.0},"level":2}"#;
        assert_eq!(parse_health(payload), Some(0.25));
    }

    #[test]
    fn zero_health_and_overheal_are_bounded() {
        assert_eq!(
            parse_health(br#"{"championStats":{"currentHealth":0,"maxHealth":100}}"#),
            Some(0.0)
        );
        assert_eq!(
            parse_health(br#"{"championStats":{"currentHealth":110,"maxHealth":100}}"#),
            Some(1.0)
        );
    }

    #[test]
    fn unavailable_stats_do_not_become_critical_health() {
        for payload in [
            r#"{"championStats":{"currentHealth":0,"maxHealth":0}}"#,
            r#"{"championStats":{"currentHealth":-1,"maxHealth":100}}"#,
            r#"{"championStats":{"maxHealth":100}}"#,
            r#"{"events":[]}"#,
        ] {
            assert!(parse_health(payload.as_bytes()).is_none(), "{payload}");
        }
    }
}
