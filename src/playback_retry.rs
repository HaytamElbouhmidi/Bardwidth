//! Bardwidth v0.16.0 | Bounded retries for temporary online playback failures.

use std::{
    collections::BTreeMap,
    fmt,
    time::{Duration, Instant},
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FailureKind {
    Temporary,
    RateLimited,
    Permanent,
    Cancelled,
}

#[derive(Clone, Debug)]
pub struct Failure {
    pub kind: FailureKind,
    pub message: String,
}

impl Failure {
    pub fn new(kind: FailureKind, message: impl Into<String>) -> Self {
        Self {
            kind,
            message: message.into(),
        }
    }

    pub fn recoverable(&self) -> bool {
        matches!(self.kind, FailureKind::Temporary | FailureKind::RateLimited)
    }
}

impl fmt::Display for Failure {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.message.fmt(f)
    }
}

impl From<String> for Failure {
    fn from(message: String) -> Self {
        // Unclassified decoder and local setup failures do not cause retry loops.
        Self::new(FailureKind::Permanent, message)
    }
}

impl From<&str> for Failure {
    fn from(message: &str) -> Self {
        message.to_owned().into()
    }
}

pub fn transport_failure(message: &str) -> Failure {
    let lower = message.to_ascii_lowercase();
    let kind = if lower.contains("canceled") {
        FailureKind::Cancelled
    } else if lower.contains("429")
        || lower.contains("limiting")
        || lower.contains("too many requests")
    {
        FailureKind::RateLimited
    } else if lower.contains("could not download")
        || lower.contains("too long")
        || lower.contains("timed out")
        || lower.contains("connection")
        || lower.contains("network")
        || lower.contains("music search is unavailable")
        || lower.contains("music discovery stopped")
        || lower.contains("could not read the youtube music search results")
    {
        FailureKind::Temporary
    } else {
        FailureKind::Permanent
    };
    Failure::new(kind, message)
}

#[derive(Clone)]
struct Attempt {
    count: u8,
    next: Instant,
    waiting: bool,
}

#[derive(Default)]
pub struct RetryBook {
    attempts: BTreeMap<String, Attempt>,
    rate_limit_until: Option<Instant>,
    network_until: Option<Instant>,
    released: Vec<String>,
}

impl RetryBook {
    pub fn failed(&mut self, id: &str, error: &Failure, now: Instant) {
        if !error.recoverable() {
            self.attempts.remove(id);
            return;
        }
        if self.attempts.len() >= 64
            && !self.attempts.contains_key(id)
            && let Some(oldest) = self
                .attempts
                .iter()
                .min_by_key(|(_, value)| value.next)
                .map(|(key, _)| key.clone())
        {
            self.attempts.remove(&oldest);
            self.released.push(oldest);
        }
        let count = self
            .attempts
            .get(id)
            .map_or(0, |attempt| attempt.count.saturating_add(1));
        let seconds = match error.kind {
            FailureKind::RateLimited => (120_u64 << count.min(3)).min(600),
            _ => (8_u64 << count.min(4)).min(120),
        };
        let next = now + Duration::from_secs(seconds);
        if error.kind == FailureKind::RateLimited {
            self.rate_limit_until = Some(self.rate_limit_until.map_or(next, |old| old.max(next)));
        } else {
            self.network_until = Some(self.network_until.map_or(next, |old| old.max(next)));
        }
        self.attempts.insert(
            id.to_owned(),
            Attempt {
                count,
                next,
                waiting: true,
            },
        );
    }

    pub fn release_due(&mut self, now: Instant) -> Vec<String> {
        if !self.can_attempt(now) {
            return Vec::new();
        }
        let mut released = std::mem::take(&mut self.released);
        for (id, attempt) in &mut self.attempts {
            if attempt.waiting && attempt.next <= now {
                attempt.waiting = false;
                released.push(id.clone());
            }
        }
        released
    }

    pub fn can_attempt(&self, now: Instant) -> bool {
        self.rate_limit_until.is_none_or(|until| until <= now)
            && self.network_until.is_none_or(|until| until <= now)
    }

    pub fn next_due(&self) -> Option<Instant> {
        self.attempts
            .values()
            .filter(|attempt| attempt.waiting)
            .map(|attempt| {
                attempt
                    .next
                    .max(self.rate_limit_until.unwrap_or(attempt.next))
                    .max(self.network_until.unwrap_or(attempt.next))
            })
            .min()
    }

    pub fn succeeded(&mut self, id: &str) {
        self.attempts.remove(id);
    }

    pub fn retry_now(&mut self, now: Instant) {
        self.network_until = None;
        // A manual request can retry network failures but respects a server rate limit.
        for attempt in self.attempts.values_mut() {
            attempt.next = now;
            attempt.waiting = true;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn temporary_retry_backs_off_and_success_resets_it() {
        let mut retries = RetryBook::default();
        let now = Instant::now();
        let error = Failure::new(FailureKind::Temporary, "Connection interrupted");
        retries.failed("a", &error, now);
        assert!(retries.release_due(now + Duration::from_secs(7)).is_empty());
        assert_eq!(retries.release_due(now + Duration::from_secs(8)), ["a"]);
        assert!(retries.release_due(now + Duration::from_secs(9)).is_empty());
        retries.failed("a", &error, now + Duration::from_secs(8));
        assert_eq!(retries.next_due(), Some(now + Duration::from_secs(24)));
        retries.succeeded("a");
        retries.failed("a", &error, now + Duration::from_secs(24));
        assert_eq!(retries.next_due(), Some(now + Duration::from_secs(32)));
    }

    #[test]
    fn rate_limit_blocks_other_tracks_and_manual_retry_does_not_bypass_it() {
        let now = Instant::now();
        let mut retries = RetryBook::default();
        retries.failed(
            "a",
            &Failure::new(FailureKind::RateLimited, "Rate limit"),
            now,
        );
        retries.failed("b", &Failure::new(FailureKind::Temporary, "Network"), now);
        retries.retry_now(now);
        assert!(!retries.can_attempt(now + Duration::from_secs(119)));
        assert!(
            retries
                .release_due(now + Duration::from_secs(119))
                .is_empty()
        );
        assert_eq!(
            retries.release_due(now + Duration::from_secs(120)),
            ["a", "b"]
        );
    }

    #[test]
    fn permanent_and_cancelled_errors_never_retry() {
        let mut retries = RetryBook::default();
        for kind in [FailureKind::Permanent, FailureKind::Cancelled] {
            retries.failed("a", &Failure::new(kind, "Unavailable"), Instant::now());
            assert!(retries.next_due().is_none());
        }
    }
}
