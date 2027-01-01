//! Pure danmaku stream connection/outage state tracking.

use std::time::Duration;

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};

/// Default outage duration after which a disconnect notification is suggested.
pub const DANMAKU_OUTAGE_NOTIFY_THRESHOLD: Duration = Duration::from_secs(300);

/// State transitions and threshold hints for one danmaku stream.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DanmakuConnectionEvent {
    /// The stream transitioned from disconnected to connected.
    Connected,
    /// The stream transitioned from connected to disconnected.
    Disconnected,
    /// The stream has remained disconnected for at least the configured threshold.
    OutageThresholdReached,
}

/// Tracks connected/disconnected state, transition timestamps, and outage hints.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DanmakuConnectionTracker {
    connected: bool,
    changed_at: DateTime<Utc>,
    disconnected_since: Option<DateTime<Utc>>,
    outage_notified: bool,
}

impl DanmakuConnectionTracker {
    /// Create a tracker for the given initial state at `now`.
    pub fn new(connected: bool, now: DateTime<Utc>) -> Self {
        Self {
            connected,
            changed_at: now,
            disconnected_since: (!connected).then_some(now),
            outage_notified: false,
        }
    }

    /// Whether the stream is currently connected.
    pub const fn is_connected(&self) -> bool {
        self.connected
    }

    /// When the current connected or disconnected state began.
    pub const fn state_since(&self) -> DateTime<Utc> {
        self.changed_at
    }

    /// When the current outage began, if disconnected.
    pub const fn disconnected_since(&self) -> Option<DateTime<Utc>> {
        self.disconnected_since
    }

    /// Whether the outage threshold hint has already been emitted for this outage.
    pub const fn outage_notified(&self) -> bool {
        self.outage_notified
    }

    /// Duration of the current outage, or `None` while connected.
    pub fn disconnected_for(&self, now: DateTime<Utc>) -> Option<Duration> {
        self.disconnected_since
            .map(|since| elapsed_since(now, since))
    }

    /// Transition to connected, returning [`DanmakuConnectionEvent::Connected`] on change.
    pub fn set_connected(&mut self, now: DateTime<Utc>) -> Option<DanmakuConnectionEvent> {
        if self.connected {
            return None;
        }
        self.connected = true;
        self.changed_at = now;
        self.disconnected_since = None;
        self.outage_notified = false;
        Some(DanmakuConnectionEvent::Connected)
    }

    /// Transition to disconnected, returning [`DanmakuConnectionEvent::Disconnected`] on change.
    pub fn set_disconnected(&mut self, now: DateTime<Utc>) -> Option<DanmakuConnectionEvent> {
        if !self.connected {
            return None;
        }
        self.connected = false;
        self.changed_at = now;
        self.disconnected_since = Some(now);
        self.outage_notified = false;
        Some(DanmakuConnectionEvent::Disconnected)
    }

    /// Observe the current connection state and report a transition when it changed.
    pub fn observe(
        &mut self,
        connected: bool,
        now: DateTime<Utc>,
    ) -> Option<DanmakuConnectionEvent> {
        if connected {
            self.set_connected(now)
        } else {
            self.set_disconnected(now)
        }
    }

    /// Whether an outage threshold hint is due and not yet emitted.
    pub fn outage_notice_due(&self, now: DateTime<Utc>, threshold: Duration) -> bool {
        !self.connected
            && !self.outage_notified
            && self
                .disconnected_for(now)
                .is_some_and(|elapsed| elapsed >= threshold)
    }

    /// Emit the one-shot [`DanmakuConnectionEvent::OutageThresholdReached`] hint when due.
    pub fn poll_outage_notice(
        &mut self,
        now: DateTime<Utc>,
        threshold: Duration,
    ) -> Option<DanmakuConnectionEvent> {
        if !self.outage_notice_due(now, threshold) {
            return None;
        }
        self.outage_notified = true;
        Some(DanmakuConnectionEvent::OutageThresholdReached)
    }

    /// Emit the five-minute outage hint when due.
    pub fn poll_default_outage_notice(
        &mut self,
        now: DateTime<Utc>,
    ) -> Option<DanmakuConnectionEvent> {
        self.poll_outage_notice(now, DANMAKU_OUTAGE_NOTIFY_THRESHOLD)
    }
}

fn elapsed_since(now: DateTime<Utc>, since: DateTime<Utc>) -> Duration {
    now.signed_duration_since(since)
        .to_std()
        .unwrap_or(Duration::ZERO)
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::TimeZone;

    fn at(second: i64) -> DateTime<Utc> {
        Utc.timestamp_opt(1_790_000_000 + second, 0)
            .single()
            .unwrap()
    }

    #[test]
    fn tracks_transitions_and_emits_five_minute_hint_once() {
        let mut tracker = DanmakuConnectionTracker::new(true, at(0));
        assert_eq!(tracker.observe(true, at(1)), None);
        assert_eq!(
            tracker.observe(false, at(10)),
            Some(DanmakuConnectionEvent::Disconnected)
        );
        assert_eq!(tracker.disconnected_since(), Some(at(10)));
        assert!(!tracker.outage_notice_due(at(309), DANMAKU_OUTAGE_NOTIFY_THRESHOLD));
        assert_eq!(
            tracker.poll_default_outage_notice(at(310)),
            Some(DanmakuConnectionEvent::OutageThresholdReached)
        );
        assert_eq!(tracker.poll_default_outage_notice(at(400)), None);
        assert_eq!(
            tracker.observe(true, at(401)),
            Some(DanmakuConnectionEvent::Connected)
        );
        assert_eq!(tracker.disconnected_since(), None);
        assert_eq!(tracker.state_since(), at(401));
        assert_eq!(tracker.disconnected_for(at(402)), None);
    }

    #[test]
    fn starts_disconnected_and_reports_elapsed_duration() {
        let mut tracker = DanmakuConnectionTracker::new(false, at(0));
        assert!(!tracker.is_connected());
        assert_eq!(
            tracker.disconnected_for(at(125)),
            Some(Duration::from_secs(125))
        );
        assert_eq!(tracker.set_disconnected(at(130)), None);
        assert_eq!(tracker.state_since(), at(0));
        assert_eq!(
            tracker.set_connected(at(131)),
            Some(DanmakuConnectionEvent::Connected)
        );
    }
}
