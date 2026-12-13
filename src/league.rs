//! Bardwidth v0.15.0 | Fresh optional player health, subordinate to explicit match phases.

#[cfg(any(windows, test))]
use serde::Deserialize;

#[cfg(any(windows, test))]
fn parse_health(response: &[u8]) -> Option<f32> {
    #[derive(Deserialize)]
    #[serde(rename_all = "camelCase")]
    struct Player {
        champion_stats: ChampionStats,
    }

    #[derive(Deserialize)]
    #[serde(rename_all = "camelCase")]
    struct ChampionStats {
        current_health: f64,
        max_health: f64,
    }

    let Player { champion_stats } = serde_json::from_slice(response).ok()?;
    let ChampionStats {
        current_health,
        max_health,
    } = champion_stats;
    if !current_health.is_finite()
        || !max_health.is_finite()
        || current_health < 0.0
        || max_health <= 0.0
    {
        return None;
    }
    Some((current_health / max_health).min(1.0) as f32)
}

#[cfg(not(windows))]
#[derive(Default)]
pub struct LeagueHealth {
    _unsupported: (),
}

#[cfg(not(windows))]
impl LeagueHealth {
    pub fn update(&mut self, _: bool) -> Option<f32> {
        None
    }
}

#[cfg(windows)]
pub use windows::LeagueHealth;

#[cfg(windows)]
mod windows {
    use super::parse_health;
    use std::sync::mpsc::{self, Receiver, SyncSender, TryRecvError};
    use std::thread;
    use std::time::{Duration, Instant};
    use ureq::tls::{Certificate, RootCerts, TlsConfig, TlsProvider};
    use ureq::{Agent, config::Config};

    const ACTIVE_PLAYER: &str = "https://127.0.0.1:2999/liveclientdata/activeplayer";
    const MAX_BODY: u64 = 64 * 1024;
    const POLL_INTERVAL: Duration = Duration::from_millis(500);
    const FAILURE_BACKOFF: Duration = Duration::from_secs(3);
    const MAX_SAMPLE_AGE: Duration = Duration::from_millis(1_500);
    const REQUEST_TIMEOUT: Duration = Duration::from_millis(500);

    #[derive(Default)]
    pub struct LeagueHealth {
        worker: Option<Worker>,
        next_request: Option<Instant>,
        in_flight: bool,
        active: bool,
        epoch: u64,
        last_health: Option<(Instant, f32)>,
    }

    struct Worker {
        requests: SyncSender<u64>,
        responses: Receiver<HealthResponse>,
    }

    struct HealthResponse {
        epoch: u64,
        observed_at: Instant,
        fraction: Option<f32>,
    }

    impl LeagueHealth {
        /// Accept fresh results only while the opted-in game window is in focus.
        pub fn update(&mut self, enabled: bool) -> Option<f32> {
            if self.active != enabled {
                self.active = enabled;
                self.epoch = self.epoch.wrapping_add(1);
                self.last_health = None;
            }
            let now = Instant::now();
            if let Some(worker) = self.worker.as_ref() {
                match worker.responses.try_recv() {
                    Ok(result) => {
                        self.in_flight = false;
                        if enabled && result.epoch == self.epoch {
                            self.last_health = result
                                .fraction
                                .map(|fraction| (result.observed_at, fraction));
                            if result.fraction.is_none() {
                                self.next_request = Some(now + FAILURE_BACKOFF);
                            }
                        }
                    }
                    Err(TryRecvError::Disconnected) => {
                        self.worker = None;
                        self.in_flight = false;
                        self.next_request = Some(now + FAILURE_BACKOFF);
                    }
                    Err(TryRecvError::Empty) => {}
                }
            }
            if !enabled {
                return None;
            }
            if !self.in_flight && self.next_request.is_none_or(|deadline| deadline <= now) {
                let worker = self.worker.take().or_else(Worker::start);
                self.in_flight = worker
                    .as_ref()
                    .is_some_and(|worker| worker.requests.try_send(self.epoch).is_ok());
                self.next_request = Some(
                    now + if self.in_flight {
                        POLL_INTERVAL
                    } else {
                        FAILURE_BACKOFF
                    },
                );
                self.worker = worker;
            }
            self.last_health
                .filter(|(time, _)| now.saturating_duration_since(*time) <= MAX_SAMPLE_AGE)
                .map(|(_, fraction)| fraction)
        }
    }

    impl Worker {
        fn start() -> Option<Self> {
            let (requests, inbox) = mpsc::sync_channel(1);
            let (outbox, responses) = mpsc::channel();
            thread::Builder::new()
                .name("bardwidth-league-health".to_owned())
                .spawn(move || {
                    let agent = make_agent();
                    while let Ok(epoch) = inbox.recv() {
                        let fraction = agent.as_ref().and_then(read_health);
                        let result = HealthResponse {
                            epoch,
                            observed_at: Instant::now(),
                            fraction,
                        };
                        if outbox.send(result).is_err() {
                            break;
                        }
                    }
                })
                .ok()?;
            Some(Self {
                requests,
                responses,
            })
        }
    }

    fn make_agent() -> Option<Agent> {
        // Riot's developer guide publishes this dedicated Game Client trust anchor.
        // Use it only in this agent to preserve Windows trust settings and hostname validation.
        let cert = Certificate::from_pem(include_bytes!("../windows/riotgames.pem")).ok()?;
        let tls = TlsConfig::builder()
            .provider(TlsProvider::NativeTls)
            .root_certs(RootCerts::new_with_certs(&[cert]))
            .build();
        let config = Config::builder()
            .https_only(true)
            .tls_config(tls)
            .proxy(None)
            .max_redirects(0)
            .timeout_global(Some(REQUEST_TIMEOUT))
            .build();
        Some(Agent::new_with_config(config))
    }

    fn read_health(agent: &Agent) -> Option<f32> {
        let mut response = agent
            .get(ACTIVE_PLAYER)
            .header("Accept", "application/json")
            .call()
            .ok()?;
        if response.status() != 200 {
            return None;
        }
        let bytes = response
            .body_mut()
            .with_config()
            .limit(MAX_BODY)
            .read_to_vec()
            .ok()?;
        parse_health(&bytes)
    }
}

#[cfg(test)]
mod tests {
    use super::parse_health;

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
