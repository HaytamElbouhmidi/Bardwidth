//! Bardwidth v0.20.0 | Bounded local Game Client requests with epoch isolation.

use super::LeagueObservation;
use super::protocol::{Snapshot, parse_snapshot};
use super::tracker::Tracker;
use std::sync::mpsc::{self, Receiver, SyncSender, TryRecvError};
use std::thread;
use std::time::{Duration, Instant};
use ureq::tls::{Certificate, RootCerts, TlsConfig, TlsProvider};
use ureq::{Agent, config::Config};

const ALL_GAME_DATA: &str = "https://127.0.0.1:2999/liveclientdata/allgamedata";
const MAX_BODY: u64 = 1024 * 1024;
const POLL_INTERVAL: Duration = Duration::from_millis(500);
const FAILURE_BACKOFF: Duration = Duration::from_secs(3);
const REQUEST_TIMEOUT: Duration = Duration::from_millis(500);

#[derive(Default)]
pub struct LeagueHealth {
    worker: Option<Worker>,
    next_request: Option<Instant>,
    in_flight: Option<u64>,
    active: bool,
    epoch: u64,
    tracker: Tracker,
}

struct Worker {
    requests: SyncSender<u64>,
    responses: Receiver<Response>,
}

struct Response {
    epoch: u64,
    observed_at: Instant,
    snapshot: Option<Snapshot>,
}

impl LeagueHealth {
    /// The caller enables this only for the verified active local League process.
    pub fn observe(&mut self, enabled: bool) -> Option<LeagueObservation> {
        self.observe_at(enabled, Instant::now())
    }

    pub fn reset(&mut self) {
        self.epoch = self.epoch.wrapping_add(1);
        self.in_flight = None;
        self.next_request = None;
        self.tracker.reset();
    }

    /// Compatibility for the former optional health-only integration.
    pub fn update(&mut self, enabled: bool) -> Option<f32> {
        self.observe(enabled)?.health_fraction
    }

    fn observe_at(&mut self, enabled: bool, now: Instant) -> Option<LeagueObservation> {
        if self.active != enabled {
            self.reset();
            self.active = enabled;
        }
        loop {
            let result = self
                .worker
                .as_ref()
                .map(|worker| worker.responses.try_recv());
            match result {
                Some(Ok(response)) => {
                    if self.in_flight == Some(response.epoch) {
                        self.in_flight = None;
                    }
                    if enabled && response.epoch == self.epoch {
                        if let Some(snapshot) = response.snapshot {
                            self.tracker.accept(snapshot, response.observed_at, now);
                        } else {
                            self.tracker.reset();
                            self.next_request = Some(now + FAILURE_BACKOFF);
                        }
                    }
                }
                Some(Err(TryRecvError::Disconnected)) => {
                    self.worker = None;
                    self.in_flight = None;
                    self.tracker.reset();
                    self.next_request = Some(now + FAILURE_BACKOFF);
                    break;
                }
                Some(Err(TryRecvError::Empty)) | None => break,
            }
        }
        if !enabled {
            return None;
        }
        if self.in_flight.is_none() && self.next_request.is_none_or(|deadline| deadline <= now) {
            let worker = self.worker.take().or_else(Worker::start);
            self.in_flight = worker.as_ref().and_then(|worker| {
                worker
                    .requests
                    .try_send(self.epoch)
                    .ok()
                    .map(|()| self.epoch)
            });
            self.next_request = Some(
                now + if worker.is_some() {
                    POLL_INTERVAL
                } else {
                    FAILURE_BACKOFF
                },
            );
            self.worker = worker;
        }
        self.tracker.current(now)
    }
}

impl Worker {
    fn start() -> Option<Self> {
        let (requests, inbox) = mpsc::sync_channel(1);
        let (outbox, responses) = mpsc::sync_channel(1);
        thread::Builder::new()
            .name("bardwidth-league-data".to_owned())
            .spawn(move || {
                let agent = make_agent();
                while let Ok(epoch) = inbox.recv() {
                    let observed_at = Instant::now();
                    let snapshot = agent.as_ref().and_then(read_snapshot);
                    if outbox
                        .send(Response {
                            epoch,
                            observed_at,
                            snapshot,
                        })
                        .is_err()
                    {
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
    // Riot publishes this dedicated Game Client trust anchor.
    // Keep certificate and hostname validation local to this loopback-only agent.
    let cert = Certificate::from_pem(include_bytes!("../../windows/riotgames.pem")).ok()?;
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

fn read_snapshot(agent: &Agent) -> Option<Snapshot> {
    let mut response = agent
        .get(ALL_GAME_DATA)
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
    parse_snapshot(&bytes)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::league::protocol::fixtures;

    fn mock() -> (LeagueHealth, Receiver<u64>, SyncSender<Response>) {
        let (requests, inbox) = mpsc::sync_channel(1);
        let (outbox, responses) = mpsc::sync_channel(1);
        let health = LeagueHealth {
            worker: Some(Worker {
                requests,
                responses,
            }),
            ..Default::default()
        };
        (health, inbox, outbox)
    }

    fn snapshot() -> Snapshot {
        parse_snapshot(&serde_json::to_vec(&fixtures::response(20.0, 800.0)).unwrap()).unwrap()
    }

    #[test]
    fn old_epoch_response_cannot_clear_the_new_request_or_restore_old_data() {
        let now = Instant::now();
        let (mut health, requests, responses) = mock();
        assert!(health.observe_at(true, now).is_none());
        let old_epoch = requests.try_recv().unwrap();
        health.reset();
        assert!(
            health
                .observe_at(true, now + Duration::from_millis(1))
                .is_none()
        );
        let new_epoch = requests.try_recv().unwrap();
        assert_ne!(old_epoch, new_epoch);
        responses
            .send(Response {
                epoch: old_epoch,
                observed_at: now,
                snapshot: Some(snapshot()),
            })
            .unwrap();
        assert!(
            health
                .observe_at(true, now + Duration::from_millis(10))
                .is_none()
        );
        assert_eq!(health.in_flight, Some(new_epoch));
        assert!(requests.try_recv().is_err());
        let observed_at = now + Duration::from_millis(1);
        responses
            .send(Response {
                epoch: new_epoch,
                observed_at,
                snapshot: Some(snapshot()),
            })
            .unwrap();
        let value = health
            .observe_at(true, now + Duration::from_millis(20))
            .unwrap();
        assert_eq!(value.observed_at, observed_at);
        assert_eq!(value.health_fraction, Some(0.8));
    }

    #[test]
    fn disabling_clears_state_and_discards_pending_results_without_another_request() {
        let now = Instant::now();
        let (mut health, requests, responses) = mock();
        health.observe_at(true, now);
        let epoch = requests.try_recv().unwrap();
        assert!(
            health
                .observe_at(false, now + Duration::from_millis(10))
                .is_none()
        );
        responses
            .send(Response {
                epoch,
                observed_at: now,
                snapshot: Some(snapshot()),
            })
            .unwrap();
        assert!(
            health
                .observe_at(false, now + Duration::from_millis(20))
                .is_none()
        );
        assert!(requests.try_recv().is_err());
        assert!(
            health
                .tracker
                .current(now + Duration::from_millis(20))
                .is_none()
        );
    }
}
