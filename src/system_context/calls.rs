//! Bardwidth v0.16.0 | Separate communications session identities from media streams.

use std::collections::HashSet;

#[derive(Clone, Default)]
pub(super) struct Sessions {
    count: Option<u32>,
    identities: HashSet<String>,
    lost_events: bool,
}

impl Sessions {
    pub(super) fn duck(&mut self, identity: Option<String>, count: u32) {
        self.lost_events = false;
        if count == 0 {
            self.identities.clear();
        } else if let Some(identity) = identity.filter(|id| !id.is_empty() && id.len() <= 4096)
            && self.identities.len() < 64
        {
            self.identities.insert(identity);
        }
        self.count = Some(count.max(self.identities.len() as u32));
    }

    pub(super) fn unduck(&mut self, identity: Option<&str>) {
        if self.lost_events {
            return;
        }
        let removed = identity.is_some_and(|id| self.identities.remove(id));
        let known = self.identities.len() as u32;
        self.count = Some(match self.count {
            Some(count) if removed || count > known => count.saturating_sub(1).max(known),
            _ => known,
        });
    }

    pub(super) fn active(&self) -> Option<bool> {
        self.count.map(|count| count > 0)
    }

    pub(super) fn contains(&self, identity: &str) -> bool {
        self.identities.contains(identity)
    }

    pub(super) fn unidentified(&self) -> bool {
        self.lost_events
            || self
                .count
                .is_some_and(|count| count as usize > self.identities.len())
    }

    pub(super) fn invalidate(&mut self) {
        self.count = None;
        self.identities.clear();
        self.lost_events = true;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn simultaneous_calls_keep_independent_session_identity() {
        let mut sessions = Sessions::default();
        assert_eq!(sessions.active(), None);
        sessions.duck(Some("browser-call".into()), 1);
        sessions.duck(Some("discord-call".into()), 2);
        assert_eq!(sessions.active(), Some(true));
        assert!(sessions.contains("browser-call"));
        assert!(!sessions.contains("browser-video"));
        sessions.unduck(Some("browser-call"));
        assert_eq!(sessions.active(), Some(true));
        assert!(sessions.contains("discord-call"));
        sessions.unduck(Some("discord-call"));
        assert_eq!(sessions.active(), Some(false));
    }

    #[test]
    fn unknown_session_identity_is_not_fabricated_from_a_process_name() {
        let mut sessions = Sessions::default();
        sessions.duck(None, 1);
        assert!(sessions.unidentified());
        assert_eq!(sessions.active(), Some(true));
        sessions.unduck(None);
        assert_eq!(sessions.active(), Some(false));
        sessions.duck(Some("known".into()), 2);
        assert!(sessions.unidentified());
        assert!(sessions.contains("known"));
    }

    #[test]
    fn event_loss_preserves_unknown_until_a_new_count_confirms_activity() {
        let mut sessions = Sessions::default();
        sessions.duck(Some("call".into()), 1);
        sessions.invalidate();
        assert_eq!(sessions.active(), None);
        assert!(sessions.unidentified());
        sessions.unduck(Some("call"));
        assert_eq!(sessions.active(), None);
        sessions.duck(Some("new-call".into()), 1);
        assert_eq!(sessions.active(), Some(true));
        assert!(!sessions.unidentified());
    }
}
